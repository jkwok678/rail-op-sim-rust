//! Whether a new train can only run into buffers.

use indexmap::IndexSet;

use crate::map::connectivity::{
    expected_entry_on_neighbor, link_index_for_offset, neighbor_through_link,
};
use crate::map::{RailMap, TrackId};
use crate::timetable::{Cell, track_at_cell, track_location};
use crate::track::{TrackKind, is_traversable_link_pair};

#[derive(Clone, Copy)]
struct Heading {
    track: TrackId,
    entry: u8,
}

const LINKS: [u8; 8] = [0, 1, 2, 3, 5, 6, 7, 8];

/// why: nothing where points could lead two ways, as only the signaller knows which it will be.
fn only_way_on(map: &RailMap, heading: Heading) -> Option<Heading> {
    let track = map.track(heading.track)?;
    let mut ways = LINKS.into_iter().filter(|&link| {
        (track.has_link(link) || track.is_terminus_dead_end(link))
            && is_traversable_link_pair(track.subtype(), heading.entry, link, false)
    });
    let (Some(link), None) = (ways.next(), ways.next()) else {
        return None;
    };
    let next = neighbor_through_link(map, heading.track, link)?;
    let entry = expected_entry_on_neighbor(track, link, map.track(next)?)?;
    Some(Heading { track: next, entry })
}

fn heading_of(map: &RailMap, rear: Cell, front: Cell) -> Option<Heading> {
    let track = track_at_cell(map, front)?;
    let entry = link_index_for_offset(
        rear.gx.saturating_sub(front.gx),
        rear.gy.saturating_sub(front.gy),
    )?;
    Some(Heading { track, entry })
}

pub fn faces_buffers(map: &RailMap, rear: Cell, front: Cell) -> bool {
    let mut heading = heading_of(map, rear, front);
    let starts_at = heading.and_then(|heading| track_location(map, heading.track));
    // why: a circle of plain track has no end to reach.
    let mut passed = IndexSet::new();
    while let Some(here) = heading {
        let name = track_location(map, here.track);
        if name.is_some() && name != starts_at {
            return false;
        }
        match map.track(here.track).map(|track| track.kind()) {
            Some(TrackKind::Buffer) => return true,
            Some(TrackKind::Exit) | None => return false,
            _ => {}
        }
        if !passed.insert((here.track, here.entry)) {
            return false;
        }
        heading = only_way_on(map, here);
    }
    false
}
