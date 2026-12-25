//! Where on the railway a timetable's cells and names are.

use std::collections::BTreeSet;

use icu_collator::CollatorBorrowed;
use icu_collator::options::CollatorOptions;

use super::types::Cell;
use crate::js;
use crate::map::{NamedRef, RailMap, TextId, TrackId};
use crate::track::{Track, TrackKind};

fn whole(n: f64) -> Option<i32> {
    let fits = n.fract() == 0.0 && n >= f64::from(i32::MIN) && n <= f64::from(i32::MAX);
    fits.then_some(n as i32)
}

/// Where an element in a cell is kept. `None` if that is not a place on the map.
///
/// why: element coordinates are grid cells times the map's `image_size`.
pub fn cell_to_location(map: &RailMap, cell: Cell) -> Option<(i32, i32)> {
    let step = map.image_size();
    Some((
        whole(f64::from(cell.gx) * step)?,
        whole(f64::from(cell.gy) * step)?,
    ))
}

/// The cell a place on the map is in.
pub fn location_to_cell(map: &RailMap, x: i32, y: i32) -> Cell {
    let step = map.image_size();
    Cell {
        gx: (f64::from(x) / step).floor() as i32,
        gy: (f64::from(y) / step).floor() as i32,
    }
}

pub fn track_at_cell(map: &RailMap, cell: Cell) -> Option<TrackId> {
    let (x, y) = cell_to_location(map, cell)?;
    map.track_id_at(x, y)
}

/// What a label reads, or `None` if it is blank.
fn reading(map: &RailMap, text: Option<TextId>) -> Option<&str> {
    let name = js::trim(map.text(text?)?.readable_text());
    (!name.is_empty()).then_some(name)
}

/// What a piece's own label reads, and what that of the named location on it does.
fn readings(map: &RailMap, id: TrackId) -> [Option<&str>; 2] {
    let own = map.name_of(NamedRef::Track(id));
    let riding = map
        .riding_location(id)
        .and_then(|location| map.name_of(NamedRef::NamedLocation(location)));
    [reading(map, own), reading(map, riding)]
}

fn is_location(map: &RailMap, id: TrackId) -> bool {
    map.track(id).is_some_and(|t| t.has_platform()) || map.riding_location(id).is_some()
}

/// why: the same reading as `location_names`, so a service booked to a label
/// finds the cells that label names.
pub fn track_location(map: &RailMap, id: TrackId) -> Option<&str> {
    if !is_location(map, id) {
        return None;
    }
    let [own, riding] = readings(map, id);
    own.or(riding)
}

/// why: an exit can be named although no train calls there, so its name is not among the bookable ones. A bridge or underpass can be named after its station too, but RailOS gives that name to no track, so it is not a place for a train.
pub fn track_name(map: &RailMap, id: TrackId) -> Option<&str> {
    let place = track_location(map, id);
    if place.is_some() || !is_exit(map, id) {
        return place;
    }
    reading(map, map.name_of(NamedRef::Track(id)))
}

fn is_exit(map: &RailMap, id: TrackId) -> bool {
    map.track(id).is_some_and(|t| t.kind() == TrackKind::Exit)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellInfo {
    pub name: Option<String>,
    pub is_exit: bool,
}

pub fn describe_cell(map: &RailMap, cell: Cell) -> CellInfo {
    let track = track_at_cell(map, cell);
    CellInfo {
        name: track.and_then(|id| track_name(map, id)).map(str::to_owned),
        is_exit: track.is_some_and(|id| is_exit(map, id)),
    }
}

/// Every place a train can be booked to, in the order a reader expects.
///
/// why: a timetable location is the text label, so two platforms that share one
/// are the same station. Concourses and bridges are named to complete the
/// railway, but no train calls at them, so they are not bookable.
pub fn location_names(map: &RailMap) -> Vec<String> {
    let blocks = map
        .named_locations()
        .filter_map(|(_, block)| reading(map, block.text));
    let tracks = map
        .tracks()
        .filter(|&(id, _)| is_location(map, id))
        .flat_map(|(id, _)| readings(map, id))
        .flatten();
    let names: BTreeSet<&str> = blocks.chain(tracks).collect();
    let mut names: Vec<String> = names.into_iter().map(str::to_owned).collect();
    match CollatorBorrowed::try_new(Default::default(), CollatorOptions::default()) {
        Ok(collator) => names.sort_by(|a, b| collator.compare(a, b)),
        // why: the root collation is built in, so this is only a fallback in name.
        Err(_) => names.sort(),
    }
    names
}

fn cells_of(map: &RailMap, wanted: impl Fn(&Track) -> bool) -> Vec<Cell> {
    let mut cells: Vec<Cell> = map
        .tracks()
        .filter(|(_, track)| wanted(track))
        .map(|(_, track)| location_to_cell(map, track.x, track.y))
        .collect();
    cells.sort_by_key(|cell| (cell.gy, cell.gx));
    cells
}

pub fn exit_cells(map: &RailMap) -> Vec<Cell> {
    cells_of(map, |track| track.kind() == TrackKind::Exit)
}

/// why: the start picker must offer only cells `validate_timetable_against_map`
/// accepts for a `start_new` pair: track that is not an exit and has no level crossing.
pub fn startable_cells(map: &RailMap) -> Vec<Cell> {
    cells_of(map, |track| {
        track.kind() != TrackKind::Exit && !track.has_level_crossing()
    })
}

#[cfg(test)]
mod tests;
