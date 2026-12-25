//! Inspecting the single-line practice railway built in the Build tutorial.
//!
//! why: the editor calls a railway complete even when its signals face the wrong
//! way, and trains then run straight past them. The tutorial needs to know that
//! the line can really be worked, wherever on the map it was built.

use rail_core::enums::{ExitType, SignalType};
use rail_core::map::{NamedRef, RailMap, TrackId};
use rail_core::timetable::Cell;
use rail_core::track::{Subtype, Track, TrackKind};

/// why: link numbers, which run left to right and top to bottom from 0.
const WEST: u8 = 3;
const EAST: u8 = 5;

/// why: a train takes up two squares, so it needs two platforms to stand at.
pub const STATION_SQUARES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultKind {
    Unjoined,
    WrongWaySignal,
    ExtraSignal,
    ShortStation,
    EarlyExit,
    OtherPiece,
}

/// A track piece captured along a practice line, detached from `&RailMap`.
#[derive(Debug, Clone, PartialEq)]
pub struct PracticePiece {
    pub id: TrackId,
    pub cell: Cell,
    pub kind: TrackKind,
    pub subtype: Subtype,
    pub has_platform: bool,
    pub station_text: Option<String>,
    pub runs_east: bool,
    pub main_speed: f64,
}

impl PracticePiece {
    fn from_track(map: &RailMap, id: TrackId, track: &Track) -> Self {
        let station_text = map
            .name_of(NamedRef::Track(id))
            .and_then(|text_id| map.text(text_id))
            .map(|text| text.readable_text().trim().to_owned());
        Self {
            id,
            cell: Cell {
                gx: track.x,
                gy: track.y,
            },
            kind: track.kind(),
            subtype: track.subtype(),
            has_platform: track.has_platform(),
            station_text,
            runs_east: track.preferred_directions().iter().any(|p| p.exit == EAST),
            main_speed: track.main_speed,
        }
    }
}

/// why: read west to east, and only as far as the first thing wrong with it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PracticeLine {
    pub pieces: Vec<PracticePiece>,
    pub signals: Vec<PracticePiece>,
    /// why: the straights between the two signals.
    pub station: Vec<PracticePiece>,
    pub east_exit: Option<PracticePiece>,
    pub fault: Option<FaultKind>,
}

fn fault_of(line: &PracticeLine, next: &Track) -> Option<FaultKind> {
    match next.kind() {
        TrackKind::Straight => None,
        TrackKind::Signal => {
            if next.subtype() != Subtype::Signal(SignalType::SignalRight) {
                return Some(FaultKind::WrongWaySignal);
            }
            if line.signals.len() == 2 {
                return Some(FaultKind::ExtraSignal);
            }
            if line.signals.len() == 1 && line.station.len() < STATION_SQUARES {
                Some(FaultKind::ShortStation)
            } else {
                None
            }
        }
        TrackKind::Exit => (line.signals.len() < 2).then_some(FaultKind::EarlyExit),
        _ => Some(FaultKind::OtherPiece),
    }
}

fn add_piece(line: &mut PracticeLine, piece: PracticePiece) {
    match piece.kind {
        TrackKind::Signal => line.signals.push(piece.clone()),
        TrackKind::Exit => line.east_exit = Some(piece.clone()),
        _ if line.signals.len() == 1 => line.station.push(piece.clone()),
        _ => {}
    }
    line.pieces.push(piece);
}

fn read_from(map: &RailMap, west_id: TrackId, west_exit: &Track) -> PracticeLine {
    let mut line = PracticeLine {
        pieces: vec![PracticePiece::from_track(map, west_id, west_exit)],
        signals: Vec::new(),
        station: Vec::new(),
        east_exit: None,
        fault: None,
    };
    let mut last = west_exit;
    while line.east_exit.is_none() {
        let Some(next_x) = last.x.checked_add(1) else {
            break;
        };
        let Some(next_id) = map.track_id_at(next_x, last.y) else {
            break;
        };
        let Some(next) = map.track(next_id) else {
            break;
        };
        let fault = if last.has_link(EAST) && next.has_link(WEST) {
            fault_of(&line, next)
        } else {
            Some(FaultKind::Unjoined)
        };
        if let Some(fault) = fault {
            line.fault = Some(fault);
            break;
        }
        add_piece(&mut line, PracticePiece::from_track(map, next_id, next));
        last = next;
    }
    line
}

/// why: a stray exit somewhere else must not hide the line the user is building.
pub fn read_practice_line(map: &RailMap) -> PracticeLine {
    let mut longest = PracticeLine::default();
    for (id, track) in map.tracks() {
        if track.subtype() != Subtype::Exit(ExitType::ExitLeft) {
            continue;
        }
        let line = read_from(map, id, track);
        if line.pieces.len() > longest.pieces.len() {
            longest = line;
        }
    }
    longest
}

/// why: only squares next to each other make one station.
pub fn platforms_of(line: &PracticeLine) -> &[PracticePiece] {
    let Some(first) = line.station.iter().position(|piece| piece.has_platform) else {
        return &[];
    };
    let Some(rest) = line.station.get(first..) else {
        return &[];
    };
    match rest.iter().position(|piece| !piece.has_platform) {
        Some(end) => rest.get(..end).unwrap_or(rest),
        None => rest,
    }
}

pub fn runs_east(line: &PracticeLine) -> bool {
    line.pieces.iter().all(|piece| piece.runs_east)
}

/// why: a timetable books the name, so every platform in the station must answer to one.
pub fn station_name(line: &PracticeLine) -> Option<&str> {
    let mut found: Option<&str> = None;
    for piece in platforms_of(line) {
        let name = piece.station_text.as_deref().unwrap_or("");
        if name.is_empty() {
            return None;
        }
        match found {
            None => found = Some(name),
            Some(first) if first == name => {}
            Some(_) => return None,
        }
    }
    found
}

/// why: the fixed landmarks the timetable tutorial checks, regardless of where on the grid the line was built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PracticeRailway {
    pub west_exit: Cell,
    pub next_cell: Cell,
    pub signal1: Cell,
    pub signal2: Cell,
    pub east_exit: Cell,
    pub station: String,
}

pub fn practice_railway(line: &PracticeLine) -> Option<PracticeRailway> {
    let west = line.pieces.first()?;
    let next = line.pieces.get(1)?;
    let signal1 = line.signals.first()?;
    let signal2 = line.signals.get(1)?;
    let east_exit = line.east_exit.as_ref()?;
    let station = station_name(line)?;
    Some(PracticeRailway {
        west_exit: west.cell,
        next_cell: next.cell,
        signal1: signal1.cell,
        signal2: signal2.cell,
        east_exit: east_exit.cell,
        station: station.to_owned(),
    })
}
