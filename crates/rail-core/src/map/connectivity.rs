//! How pieces join their neighbours, and which preferred directions still hold.

mod linked;
mod path;
mod report;

pub use linked::{
    LinkedTrackPair, LinkedTrackReport, find_all_linked_tracks, find_unpaired_linked_tracks,
    linked_track_pairs, linked_track_report,
};
pub use path::{
    PathOptions, PreferredDirectionRemovalResult, PreferredDirectionResult,
    clear_preferred_directions_along_path, find_path_between, resolve_path_directions,
    set_preferred_directions_along_path,
};
pub use report::{
    ConnectivityReport, DanglingLink, check_all_tracks_connected, connectivity_report,
    element_needs_name, is_railway_complete,
};

use super::ids::TrackId;
use super::rail_map::RailMap;
use crate::track::{
    LINK_CENTRE, PreferredDirection, Track, TrackKind, is_traversable_link_pair, opposite_link,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferredDirectionIssueReason {
    NotTraversable,
    NoNeighbor,
    NoReciprocal,
    NoContinuation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreferredDirectionIssue {
    pub track: TrackId,
    pub pair: PreferredDirection,
    pub reason: PreferredDirectionIssueReason,
}

/// why: RailOS numbers the 3×3 neighbourhood row-major from the top-left, and stores link 4 as the cell centre so it never joins a neighbour.
pub const LINK_OFFSETS: [(i32, i32); 9] = [
    (-1, 1),
    (0, 1),
    (1, 1),
    (-1, 0),
    (0, 0),
    (1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// The step a link points to; `None` for a number that is not 0–8.
pub fn link_offset(link: u8) -> Option<(i32, i32)> {
    LINK_OFFSETS.get(usize::from(link)).copied()
}

/// The link that points `dx`, `dy` steps away; `None` for the cell itself and any that is not a neighbour.
pub fn link_index_for_offset(dx: i32, dy: i32) -> Option<u8> {
    let offset = (dx, dy);
    (0..=8).find(|&link| link != LINK_CENTRE && link_offset(link) == Some(offset))
}

/// The link of a linked track that hops to its partner.
pub fn portal_mouth_link(track: &Track) -> Option<u8> {
    if track.kind() != TrackKind::Linked {
        return None;
    }
    (0..=8).find(|&link| link != LINK_CENTRE && track.is_terminus_dead_end(link))
}

/// The piece a train reaches by leaving through `link`.
pub fn neighbor_through_link(map: &RailMap, id: TrackId, link: u8) -> Option<TrackId> {
    let track = map.track(id)?;
    if track.is_terminus_dead_end(link) {
        return match track.kind() {
            TrackKind::Linked => map.linked_partner(id),
            _ => None,
        };
    }
    neighbor_at_link(map, track, link)
}

/// The piece in the cell a link points to, joined or not.
fn neighbor_at_link(map: &RailMap, track: &Track, link: u8) -> Option<TrackId> {
    let (dx, dy) = link_offset(link)?;
    let (x, y) = map.neighbor_cell(track.x, track.y, dx, dy)?;
    map.track_id_at(x, y)
}

/// The link by which a train leaving `track` through `link` enters `neighbor`.
pub fn expected_entry_on_neighbor(track: &Track, link: u8, neighbor: &Track) -> Option<u8> {
    if track.is_terminus_dead_end(link) && track.kind() == TrackKind::Linked {
        return portal_mouth_link(neighbor);
    }
    Some(opposite_link(link))
}

fn portal_direction_issue(
    map: &RailMap,
    id: TrackId,
    leaving: bool,
) -> Option<PreferredDirectionIssueReason> {
    if map.track(id)?.kind() != TrackKind::Linked {
        return None;
    }
    let Some((partner, mouth)) = map
        .linked_partner(id)
        .and_then(|partner| map.track(partner))
        .and_then(|partner| Some((partner, portal_mouth_link(partner)?)))
    else {
        return Some(PreferredDirectionIssueReason::NoNeighbor);
    };
    // why: a portal mouth must continue on the partner; that is the only way a route crosses the hop.
    let continues = partner
        .preferred_directions()
        .iter()
        .any(|p| mouth == if leaving { p.entry } else { p.exit });
    (!continues).then_some(PreferredDirectionIssueReason::NoContinuation)
}

fn neighbor_direction_issue(
    map: &RailMap,
    id: TrackId,
    track: &Track,
    pair: PreferredDirection,
    link: u8,
) -> Option<PreferredDirectionIssueReason> {
    let Some(neighbor) = neighbor_through_link(map, id, link).and_then(|n| map.track(n)) else {
        return Some(PreferredDirectionIssueReason::NoNeighbor);
    };
    let Some(recip) =
        expected_entry_on_neighbor(track, link, neighbor).filter(|&recip| neighbor.has_link(recip))
    else {
        return Some(PreferredDirectionIssueReason::NoReciprocal);
    };
    // why: a neighbour with no directions of its own is an unfinished route, not a broken one.
    if !neighbor.has_preferred_direction() {
        return None;
    }

    let carries = |leaving: bool| {
        neighbor
            .preferred_directions()
            .iter()
            .any(|p| recip == if leaving { p.entry } else { p.exit })
    };
    if carries(link == pair.exit) {
        return None;
    }

    // why: RailOS lets a two-way stretch end against a one-way neighbour when another pair on this cell still crosses.
    let crossed = track.preferred_directions().iter().any(|&q| {
        q != pair && ((q.exit == link && carries(true)) || (q.entry == link && carries(false)))
    });
    (!crossed).then_some(PreferredDirectionIssueReason::NoContinuation)
}

pub fn preferred_direction_issue(
    map: &RailMap,
    id: TrackId,
    pair: PreferredDirection,
) -> Option<PreferredDirectionIssueReason> {
    let track = map.track(id)?;
    let usable = |link| track.has_link(link) || track.is_terminus_dead_end(link);
    if !usable(pair.entry)
        || !usable(pair.exit)
        || !is_traversable_link_pair(track.subtype(), pair.entry, pair.exit, true)
    {
        return Some(PreferredDirectionIssueReason::NotTraversable);
    }

    [pair.entry, pair.exit].into_iter().find_map(|link| {
        if track.is_terminus_dead_end(link) {
            portal_direction_issue(map, id, link == pair.exit)
        } else {
            neighbor_direction_issue(map, id, track, pair, link)
        }
    })
}

pub fn collect_preferred_direction_issues(map: &RailMap) -> Vec<PreferredDirectionIssue> {
    let mut issues = Vec::new();
    for (track, piece) in map.tracks() {
        for &pair in piece.preferred_directions() {
            if let Some(reason) = preferred_direction_issue(map, track, pair) {
                issues.push(PreferredDirectionIssue {
                    track,
                    pair,
                    reason,
                });
            }
        }
    }
    issues
}

/// Returns how many pairs were removed.
///
/// why: a pair into empty space, a missing reciprocal, or a portal with no continuation must not survive an edit or a reload.
pub fn revalidate_preferred_directions(map: &mut RailMap) -> usize {
    let mut pruned = 0;
    // why: dropping one portal mouth can orphan its partner, so keep passing until a pass removes nothing.
    loop {
        let doomed = collect_preferred_direction_issues(map);
        let removed = doomed
            .into_iter()
            .filter(|issue| {
                map.remove_preferred_direction(issue.track, issue.pair.entry, issue.pair.exit)
            })
            .count();
        if removed == 0 {
            return pruned;
        }
        pruned += removed;
    }
}
