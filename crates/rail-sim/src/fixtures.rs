//! Railways and timetables for the engine tests.
//!
//! why: built on a default-scale map, a cell × 16, so a forgotten cell or
//! coordinate conversion fails loudly.

use rail_core::elements::{Font, Text};
use rail_core::map::connectivity::set_preferred_directions_along_path;
use rail_core::map::{NamedRef, RailMap, TrackId};
use rail_core::timetable::{Action, Cell, Service, SimTime, Timetable, TrainSpec, parse_sim_time};
use rail_core::track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind};

pub(crate) mod actions;
pub(crate) mod play;
mod session;

pub(crate) use session::{Session, session, session_with};

pub(crate) const CELL: i32 = 16;

pub(crate) const TRAIN: TrainSpec = TrainSpec {
    start_speed_kmh: 0.0,
    max_speed_kmh: 120.0,
    mass_tonnes: 200.0,
    brake_force_tonnes: 100.0,
    power_kw: 2000.0,
    signaller_speed_kmh: None,
};

pub(crate) fn t(text: &str) -> SimTime {
    parse_sim_time(text).unwrap()
}

pub(crate) fn cell(gx: i32, gy: i32) -> Cell {
    Cell { gx, gy }
}

pub(crate) fn track_at(map: &RailMap, gx: i32, gy: i32) -> TrackId {
    let found = map.track_id_at(gx * CELL, gy * CELL);
    found.unwrap_or_else(|| panic!("no track at ({gx}, {gy})"))
}

/// Puts plain track in a cell, by the names of the map file.
pub(crate) fn place(map: &mut RailMap, gx: i32, gy: i32, kind: TrackKind, subtype: &str) {
    place_with(map, gx, gy, kind, subtype, TrackDataOptions::default());
}

pub(crate) fn place_with(
    map: &mut RailMap,
    gx: i32,
    gy: i32,
    kind: TrackKind,
    subtype: &str,
    options: TrackDataOptions,
) {
    let subtype = Subtype::of(kind, subtype).unwrap();
    let data = TrackData::with_options(subtype, options);
    map.add_track(data, gx * CELL, gy * CELL).unwrap();
}

pub(crate) fn platform() -> TrackDataOptions {
    TrackDataOptions {
        platform1: true,
        ..TrackDataOptions::default()
    }
}

pub(crate) fn level_crossing() -> TrackDataOptions {
    TrackDataOptions {
        level_crossing: true,
        ..TrackDataOptions::default()
    }
}

pub(crate) fn direct(map: &mut RailMap, from: (i32, i32), to: (i32, i32)) {
    let start = track_at(map, from.0, from.1);
    let end = track_at(map, to.0, to.1);
    set_preferred_directions_along_path(map, start, end).unwrap();
}

/// Sets one preferred direction by hand.
pub(crate) fn prefer(map: &mut RailMap, (gx, gy): (i32, i32), entry: u8, exit: u8) {
    let id = track_at(map, gx, gy);
    assert!(map.add_preferred_direction(id, entry, exit));
}

/// A straight railway from tokens, one per cell left to right along `gy = 0`
/// from `gx = 0`, preferred both ways end to end:
///
/// - `X` an exit (its open side faces the rest of the line)
/// - `-` plain straight, `P` a straight platform, `L` a level crossing
/// - `>` / `<` a signal for traffic running right / left
/// - `s` a ground signal for traffic running right
/// - `]` / `[` buffer stops at the right / left end
pub(crate) fn line(tokens: &str) -> RailMap {
    let mut map = one_way_line(tokens);
    direct(&mut map, (last_of(tokens), 0), (0, 0));
    map
}

/// As `line`, but preferred left to right only.
pub(crate) fn one_way_line(tokens: &str) -> RailMap {
    let mut map = RailMap::new();
    let last = last_of(tokens);
    for (gx, token) in (0..).zip(tokens.chars()) {
        place_token(&mut map, gx, token, last);
    }
    direct(&mut map, (0, 0), (last, 0));
    map
}

fn last_of(tokens: &str) -> i32 {
    i32::try_from(tokens.len()).unwrap() - 1
}

fn place_token(map: &mut RailMap, gx: i32, token: char, last: i32) {
    let (first, last) = (gx == 0, gx == last);
    let plain = TrackDataOptions::default();
    let shunt = TrackDataOptions {
        aspect: SignalAspect::Shunt.value(),
        ..plain
    };
    let (kind, subtype, options) = match token {
        // why: EXITLEFT's open link is on the right, so it sits at the left end.
        'X' if first => (TrackKind::Exit, "EXITLEFT", plain),
        'X' => (TrackKind::Exit, "EXITRIGHT", plain),
        '-' => (TrackKind::Straight, "STRAIGHTH", plain),
        'P' => (TrackKind::Straight, "STRAIGHTH", platform()),
        'L' => (TrackKind::Straight, "STRAIGHTH", level_crossing()),
        '>' => (TrackKind::Signal, "SIGNALRIGHT", plain),
        '<' => (TrackKind::Signal, "SIGNALLEFT", plain),
        's' => (TrackKind::Signal, "SIGNALRIGHT", shunt),
        ']' if last => (TrackKind::Buffer, "BUFFERRIGHT", plain),
        '[' if first => (TrackKind::Buffer, "BUFFERLEFT", plain),
        _ => panic!("line fixture has no track for {token} at {gx}"),
    };
    place_with(map, gx, 0, kind, subtype, options);
}

/// One shared label across `gxs` on a row, the way the editor names a station.
pub(crate) fn name_cells(map: &mut RailMap, gxs: &[i32], gy: i32, name: &str) {
    let (x, y) = (f64::from(gxs[0] * CELL), f64::from(gy * CELL));
    let text = map.add_text(Text::new(x, y, name, Font::new("sans-serif", 12.0)));
    for &gx in gxs {
        let track = NamedRef::Track(track_at(map, gx, gy));
        assert!(map.set_name(track, Some(text)));
    }
}

/// Two one-way lines joined by a pair of linked tracks, run left to right:
///
/// ```text
///  row 0:  X(0) -(1) >(2) -(3) LR(4)          ← mouth on the right
///  row 3:  LL(0) -(1) >(2) -(3) X(4)          ← mouth on the left
/// ```
///
/// Without `paired` the portals are left unconnected.
pub(crate) fn linked_line(paired: bool) -> RailMap {
    let mut map = RailMap::new();
    place(&mut map, 0, 0, TrackKind::Exit, "EXITLEFT");
    place(&mut map, 1, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 2, 0, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 3, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 4, 0, TrackKind::Linked, "LINKRIGHT");
    place(&mut map, 0, 3, TrackKind::Linked, "LINKLEFT");
    place(&mut map, 1, 3, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 2, 3, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 3, 3, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 4, 3, TrackKind::Exit, "EXITRIGHT");
    if paired {
        let (east, west) = (track_at(&map, 4, 0), track_at(&map, 0, 3));
        assert!(map.connect_linked_tracks(east, west));
        direct(&mut map, (0, 0), (4, 3));
    } else {
        direct(&mut map, (0, 0), (4, 0));
        direct(&mut map, (0, 3), (4, 3));
    }
    map
}

/// A passing loop between two exits, preferred both ways:
///
/// ```text
///  row 1:              ╱(3,1)‾(4,1)╲
///  row 0:  X(0) -(1) SW(2)  -(3) -(4)  SW(5) -(6) X(7)
/// ```
///
/// Cells 2 and 5 are switches; the loop runs through (3,1) and (4,1).
pub(crate) fn passing_loop() -> RailMap {
    let mut map = RailMap::new();
    place(&mut map, 0, 0, TrackKind::Exit, "EXITLEFT");
    place(&mut map, 1, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 2, 0, TrackKind::Switch, "SWITCH1"); // stem 3, through 5, diverge 2 (up-right)
    place(&mut map, 3, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 4, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 5, 0, TrackKind::Switch, "SWITCH2"); // stem 5, through 3, diverge 0 (up-left)
    place(&mut map, 6, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 7, 0, TrackKind::Exit, "EXITRIGHT");
    place(&mut map, 3, 1, TrackKind::Curved, "CURVE1"); // 6 ↔ 5
    place(&mut map, 4, 1, TrackKind::Curved, "CURVE2"); // 3 ↔ 8
    direct(&mut map, (0, 0), (7, 0));
    direct(&mut map, (7, 0), (0, 0));
    // The loop, both ways, through the diverging legs.
    for (at, a, b) in [
        ((2, 0), 3, 2),
        ((3, 1), 6, 5),
        ((4, 1), 3, 8),
        ((5, 0), 0, 5),
    ] {
        prefer(&mut map, at, a, b);
        prefer(&mut map, at, b, a);
    }
    map
}

/// A passing loop with a signal on each leg after the facing points, traffic
/// running right:
///
/// ```text
///  row 1:              ╱(3,1)>(4,1)‾(5,1)╲
///  row 0:  X(0) >(1) SW(2) >(3) -(4) -(5) SW(6) -(7) X(8)
/// ```
///
/// Main signal at (3,0), loop signal at (4,1). Without `loop_preferred` the
/// loop has no preferred directions.
pub(crate) fn signalled_loop(loop_preferred: bool) -> RailMap {
    let mut map = RailMap::new();
    place(&mut map, 0, 0, TrackKind::Exit, "EXITLEFT");
    place(&mut map, 1, 0, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 2, 0, TrackKind::Switch, "SWITCH1");
    place(&mut map, 3, 0, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 4, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 5, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 6, 0, TrackKind::Switch, "SWITCH2");
    place(&mut map, 7, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 8, 0, TrackKind::Exit, "EXITRIGHT");
    place(&mut map, 3, 1, TrackKind::Curved, "CURVE1");
    place(&mut map, 4, 1, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 5, 1, TrackKind::Curved, "CURVE2");
    // Set by hand, main line both ways and the loop (below) one way only.
    for gx in 0..=8 {
        prefer(&mut map, (gx, 0), 3, 5);
        prefer(&mut map, (gx, 0), 5, 3);
    }
    if loop_preferred {
        prefer(&mut map, (2, 0), 3, 2);
        prefer(&mut map, (3, 1), 6, 5);
        prefer(&mut map, (4, 1), 3, 5);
        prefer(&mut map, (5, 1), 3, 8);
        prefer(&mut map, (6, 0), 0, 5);
    }
    map
}

/// Two lines running right, joined by a crossover from the lower to the upper:
///
/// ```text
///  row 1:  X(0) >(1) -(2) SW(3) -(4) X(5)
///                       ╱
///  row 0:  X(0) >(1) SW(2) -(3) -(4) X(5)
/// ```
pub(crate) fn crossover_points() -> RailMap {
    let mut map = RailMap::new();
    for gy in [0, 1] {
        place(&mut map, 0, gy, TrackKind::Exit, "EXITLEFT");
        place(&mut map, 1, gy, TrackKind::Signal, "SIGNALRIGHT");
        place(&mut map, 4, gy, TrackKind::Straight, "STRAIGHTH");
        place(&mut map, 5, gy, TrackKind::Exit, "EXITRIGHT");
    }
    place(&mut map, 2, 0, TrackKind::Switch, "SWITCH1"); // stem 3, through 5, diverge 2 (up-right)
    place(&mut map, 3, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 2, 1, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 3, 1, TrackKind::Switch, "SWITCH4"); // stem 5, through 3, diverge 6 (down-left)
    direct(&mut map, (0, 0), (5, 0));
    direct(&mut map, (0, 1), (5, 1));
    prefer(&mut map, (2, 0), 3, 2);
    prefer(&mut map, (3, 1), 6, 5);
    map
}

/// A one-way line running right crossed by a one-way line running down, on a
/// level crossover or, with `flyover`, a grade-separated flyover:
///
/// ```text
///  col 4:                 X(4,0) ▼(4,1)
///  row 2:  X(0) -(1) >(2) -(3) +(4) -(5) X(6)
///  col 4:                 -(4,3) X(4,4)
/// ```
pub(crate) fn crossing_lines(flyover: bool) -> RailMap {
    let mut map = RailMap::new();
    place(&mut map, 0, 2, TrackKind::Exit, "EXITLEFT");
    place(&mut map, 1, 2, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 2, 2, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 3, 2, TrackKind::Straight, "STRAIGHTH");
    if flyover {
        place(&mut map, 4, 2, TrackKind::Flyover, "FLYOVER1");
    } else {
        place(&mut map, 4, 2, TrackKind::Crossover, "CROSSOVER1");
    }
    place(&mut map, 5, 2, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 6, 2, TrackKind::Exit, "EXITRIGHT");
    place(&mut map, 4, 0, TrackKind::Exit, "EXITDOWN");
    place(&mut map, 4, 1, TrackKind::Signal, "SIGNALUP");
    place(&mut map, 4, 3, TrackKind::Straight, "STRAIGHTV");
    place(&mut map, 4, 4, TrackKind::Exit, "EXITUP");
    direct(&mut map, (0, 2), (6, 2));
    direct(&mut map, (4, 0), (4, 4));
    map
}

/// Two one-way lines whose diagonals cross at the corner between four cells,
/// sharing none of them:
///
/// ```text
///  row 1:  X(0) -(1) -(2) ╮(3) ╭(4) -(5) X(6)     ← exits right, and left
///                            ╳
///  row 0:  X(0) -(1) >(2) ╯(3) ╰(4) <(5) X(6)     ← signals each way in
/// ```
///
/// The rising line runs (0,0) to (6,1); the falling one runs (6,0) to (0,1).
/// With `bay`, the rising one ends in a platform, (5,1) to (7,1), and buffers.
pub(crate) fn crossed_diagonals(bay: bool) -> RailMap {
    let mut map = RailMap::new();
    place(&mut map, 0, 0, TrackKind::Exit, "EXITLEFT");
    place(&mut map, 1, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 2, 0, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 3, 0, TrackKind::Curved, "CURVE4"); // 3 ↔ 2
    place(&mut map, 4, 1, TrackKind::Curved, "CURVE1"); // 6 ↔ 5
    if bay {
        for gx in 5..=7 {
            place_with(
                &mut map,
                gx,
                1,
                TrackKind::Straight,
                "STRAIGHTH",
                platform(),
            );
        }
        place(&mut map, 8, 1, TrackKind::Buffer, "BUFFERRIGHT");
    } else {
        place(&mut map, 5, 1, TrackKind::Straight, "STRAIGHTH");
        place(&mut map, 6, 1, TrackKind::Exit, "EXITRIGHT");
    }
    place(&mut map, 6, 0, TrackKind::Exit, "EXITRIGHT");
    place(&mut map, 5, 0, TrackKind::Signal, "SIGNALLEFT");
    place(&mut map, 4, 0, TrackKind::Curved, "CURVE3"); // 5 ↔ 0
    place(&mut map, 3, 1, TrackKind::Curved, "CURVE2"); // 8 ↔ 3
    place(&mut map, 2, 1, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 1, 1, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 0, 1, TrackKind::Exit, "EXITLEFT");
    direct(&mut map, (0, 0), (if bay { 8 } else { 6 }, 1));
    direct(&mut map, (6, 0), (0, 1));
    map
}

/// A timetable that starts at 06:00.
pub(crate) fn timetable(services: Vec<Service>) -> Timetable {
    Timetable {
        version: 1,
        title: None,
        start_time: t("06:00"),
        services,
        comments: Vec::new(),
    }
}

/// A service with its own train. Change the fields of the result for anything else.
pub(crate) fn service(reference: &str, actions: Vec<Action>) -> Service {
    Service {
        reference: reference.to_owned(),
        description: None,
        train: Some(TRAIN),
        actions,
        repeat: None,
    }
}

mod tests;
