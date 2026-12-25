//! The art operate mode puts in place of a cell's usual one: signal aspects, point lies and barriers.

use indexmap::IndexMap;
use rail_core::enums::{SignalType, StraightType, SwitchType};
use rail_core::timetable::Cell;
use rail_core::track::SignalAspect;
use rail_sim::types::BarrierState;
use rail_sim::view_types::{LevelCrossingView, SimView};

use crate::operate_geometry::{Lamp, signal_lamp};

/// The direction of a signal's subtype as its art files spell it.
fn direction(subtype: SignalType) -> &'static str {
    match subtype {
        SignalType::SignalLeft => "Left",
        SignalType::SignalRight => "Right",
        SignalType::SignalDown => "Down",
        SignalType::SignalUp => "Up",
        SignalType::SignalLeftUp => "LeftUp",
        SignalType::SignalRightUp => "RightUp",
        SignalType::SignalLeftDown => "LeftDown",
        SignalType::SignalRightDown => "RightDown",
    }
}

/// The files drawn, bottom to top, in place of a signal's usual art.
pub fn signal_art(
    subtype: SignalType,
    aspect: i32,
    capability: i32,
    calling_on: bool,
    failed: bool,
) -> Vec<String> {
    let lamp = signal_lamp(aspect, capability);
    let direction = direction(subtype);
    if capability == SignalAspect::Shunt.value() {
        let state = match (failed, lamp == Lamp::Red && !calling_on) {
            (true, _) => "Failed",
            (false, true) => "Red",
            (false, false) => "White",
        };
        return vec![format!("shunt{direction}{state}.svg")];
    }
    let base = format!("signal{direction}");
    // why: RailOS draws a failed signal the same whether or not it is calling a train on.
    if failed {
        return vec![format!("{base}Failed.svg")];
    }
    if calling_on {
        return vec![format!("{base}.svg"), format!("{base}CallingOn.svg")];
    }
    let suffix = match lamp {
        Lamp::Red => "",
        Lamp::Yellow => "Yellow",
        Lamp::DoubleYellow => "DoubleYellow",
        Lamp::Green | Lamp::White => "Green",
    };
    vec![format!("{base}{suffix}.svg")]
}

/// why: RailOS's fillet table (TrackUnit.cpp). First the straight or left-fork
/// rail, then the diverging or right-fork one. Our link numbers are not that order.
const fn fillet_links(subtype: SwitchType) -> [(u8, u8); 2] {
    use SwitchType as S;
    match subtype {
        S::SwitchTight1 => [(3, 5), (3, 1)],
        S::SwitchTight2 => [(5, 3), (5, 1)],
        S::SwitchTight3 => [(3, 5), (3, 7)],
        S::SwitchTight4 => [(5, 3), (5, 7)],
        S::SwitchTight5 => [(7, 1), (7, 3)],
        S::SwitchTight6 => [(7, 1), (7, 5)],
        S::SwitchTight7 => [(1, 7), (1, 3)],
        S::SwitchTight8 => [(1, 7), (1, 5)],
        S::Switch1 => [(3, 5), (3, 2)],
        S::Switch2 => [(5, 3), (5, 0)],
        S::Switch3 => [(3, 5), (3, 8)],
        S::Switch4 => [(5, 3), (5, 6)],
        S::Switch5 => [(7, 1), (7, 0)],
        S::Switch6 => [(7, 1), (7, 2)],
        S::Switch7 => [(1, 7), (1, 6)],
        S::Switch8 => [(1, 7), (1, 8)],
        S::Switch9 => [(8, 0), (8, 1)],
        S::Switch10 => [(6, 2), (6, 1)],
        S::Switch11 => [(2, 6), (2, 7)],
        S::Switch12 => [(0, 8), (0, 7)],
        S::Switch13 => [(8, 0), (8, 3)],
        S::Switch14 => [(6, 2), (6, 5)],
        S::Switch15 => [(2, 6), (2, 3)],
        S::Switch16 => [(0, 8), (0, 5)],
        S::SwitchSplit1 => [(3, 2), (3, 8)],
        S::SwitchSplit2 => [(5, 6), (5, 0)],
        S::SwitchSplit3 => [(2, 7), (2, 3)],
        S::SwitchSplit4 => [(6, 1), (6, 5)],
        S::SwitchSplit5 => [(8, 3), (8, 1)],
        S::SwitchSplit6 => [(0, 5), (0, 7)],
        S::SwitchSplit7 => [(7, 0), (7, 2)],
        S::SwitchSplit8 => [(1, 8), (1, 6)],
    }
}

/// The gapped points and then the rail they lie for. `None` for a rail the points do not have.
pub fn points_art(subtype: SwitchType, a: u8, b: u8) -> Option<[String; 2]> {
    let same = |(x, y): (u8, u8)| (x, y) == (a, b) || (y, x) == (a, b);
    let [first, second] = fillet_links(subtype);
    let diverging = if same(first) {
        false
    } else if same(second) {
        true
    } else {
        return None;
    };
    let name = subtype.as_str();
    // why: the longer of the prefixes that start alike comes first.
    let (family, number) = [
        ("SWITCHTIGHT", "switchTight"),
        ("SWITCHSPLIT", "switchSplit"),
        ("SWITCH", "switch"),
    ]
    .iter()
    .find_map(|&(upper, file)| Some((file, name.strip_prefix(upper)?)))?;
    let leg = match (family == "switchSplit", diverging) {
        (true, false) => "LeftFork",
        (true, true) => "RightFork",
        (false, false) => "Straight",
        (false, true) => "Diverging",
    };
    Some([
        format!("{family}Gapped{number}.svg"),
        format!("{family}{leg}{number}.svg"),
    ])
}

/// why: cells left out keep their usual art, so a steady signal is not redrawn.
pub fn operate_art(view: Option<&SimView>) -> IndexMap<Cell, Vec<String>> {
    let mut art = IndexMap::new();
    let Some(view) = view else {
        return art;
    };
    for s in &view.signals {
        let files = signal_art(s.subtype, s.aspect, s.aspects, s.calling_on, s.failed);
        art.insert(Cell { gx: s.gx, gy: s.gy }, files);
    }
    for p in &view.points {
        if let Some(files) = points_art(p.subtype, p.a, p.b) {
            art.insert(Cell { gx: p.gx, gy: p.gy }, files.to_vec());
        }
    }
    art
}

/// why: RailOS turns lowered barriers to lie along the track, and only on the
/// outer sides of a multi-track crossing. `None` for a diagonal, which has no art.
pub fn open_crossing_tile(
    subtype: StraightType,
    index: usize,
    count: usize,
    manual: bool,
) -> Option<String> {
    // why: H/V name the track, so a horizontal track's lowered barriers are the vertical crossing's art.
    let [only, first, last] = match subtype {
        StraightType::StraightH => ["V", "VTop", "VBottom"],
        StraightType::StraightV => ["H", "HLeft", "HRight"],
        StraightType::StraightLeftUp | StraightType::StraightRightUp => return None,
    };
    let part = if count == 1 {
        only
    } else if index == 0 {
        first
    } else if index + 1 == count {
        last
    } else {
        "Plain"
    };
    let manual = if manual { "Manual" } else { "" };
    Some(format!("levelCrossing{part}{manual}.svg"))
}

/// why: down stays open to trains; while moving, RailOS flashes that art with the phase.
fn shows_open(barriers: BarrierState, flash_on: bool) -> bool {
    match barriers {
        BarrierState::Down => true,
        BarrierState::Lowering | BarrierState::Raising => flash_on,
        BarrierState::Up => false,
    }
}

/// why: barriers up keep the usual art. Down, or mid-move on the flash phase,
/// shows the open-to-trains tile. RailOS blinks a forgotten crossing right off
/// the railway, but only zoomed out, where its barriers are too small to notice.
/// `None` hides the crossing.
pub fn crossing_art(
    view: Option<&SimView>,
    flash_on: bool,
    zoomed_out: bool,
) -> IndexMap<Cell, Option<String>> {
    let mut art = IndexMap::new();
    for lc in view.iter().flat_map(|view| &view.level_crossings) {
        if !shows_open(lc.barriers, flash_on) {
            continue;
        }
        let blinked_off = lc.forgotten && zoomed_out && !flash_on;
        // why: RailOS always draws a raising crossing red, whoever lowered it.
        let manual = lc.manual && lc.barriers != BarrierState::Raising;
        for (i, &cell) in lc.cells.iter().enumerate() {
            if let Some(file) = open_crossing_tile(lc.subtype, i, lc.cells.len(), manual) {
                art.insert(cell, (!blinked_off).then_some(file));
            }
        }
    }
    art
}

fn flashes(crossing: &LevelCrossingView) -> bool {
    crossing.forgotten
        || matches!(
            crossing.barriers,
            BarrierState::Lowering | BarrierState::Raising
        )
}

/// why: a forgotten crossing counts at any zoom, so one that was blinking is put back soon after zooming in.
pub fn crossings_flashing(view: &SimView) -> bool {
    view.level_crossings.iter().any(flashes)
}

#[cfg(test)]
mod tests;
