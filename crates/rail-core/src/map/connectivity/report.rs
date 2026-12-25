//! Whether a railway is finished, and what is still missing.

use super::linked::find_unpaired_linked_tracks;
use super::{PreferredDirectionIssue, collect_preferred_direction_issues, neighbor_at_link};
use crate::error::RailwayError;
use crate::map::{NamedRef, RailMap, TrackId};
use crate::track::{LINK_CENTRE, Track, TrackKind, opposite_link};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DanglingLink {
    pub track: TrackId,
    /// why: occupancy is not a join — an H straight beside a V straight has no reciprocal link.
    pub links: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityReport {
    pub total: usize,
    /// why: an empty map is not connected, and naming or preferred directions are a separate flag.
    pub connected: bool,
    pub complete: bool,
    pub dangling: Vec<DanglingLink>,
    pub unpaired_linked: Vec<TrackId>,
    pub unnamed: Vec<NamedRef>,
    pub undirected: Vec<TrackId>,
    pub broken_routes: Vec<PreferredDirectionIssue>,
}

/// why: this does not short-circuit, so the UI can point at the first offender rather than only a boolean.
pub fn connectivity_report(map: &RailMap) -> ConnectivityReport {
    let total = map.total_track();
    let dangling: Vec<DanglingLink> = map
        .tracks()
        .map(|(track, piece)| DanglingLink {
            track,
            links: open_links(map, piece),
        })
        .filter(|dangling| !dangling.links.is_empty())
        .collect();
    let unpaired_linked = find_unpaired_linked_tracks(map);
    let unnamed = unnamed_elements(map);
    let undirected: Vec<TrackId> = map
        .tracks()
        .filter(|(_, track)| !track.has_preferred_direction())
        .map(|(id, _)| id)
        .collect();
    let broken_routes = collect_preferred_direction_issues(map);
    let connected = total > 0 && dangling.is_empty() && unpaired_linked.is_empty();
    ConnectivityReport {
        total,
        connected,
        complete: connected
            && unnamed.is_empty()
            && undirected.is_empty()
            && broken_routes.is_empty(),
        dangling,
        unpaired_linked,
        unnamed,
        undirected,
        broken_routes,
    }
}

/// why: railway-dot-exe fills `ConnLinkPos` only when the neighbour exposes the reciprocal edge, so an H beside a V is not joined.
fn open_links(map: &RailMap, track: &Track) -> Vec<u8> {
    let joined = |link| {
        neighbor_at_link(map, track, link)
            .and_then(|id| map.track(id))
            .is_some_and(|neighbor| neighbor.has_link(opposite_link(link)))
    };
    (0..=8)
        .filter(|&link| link != LINK_CENTRE && track.has_link(link) && !joined(link))
        .collect()
}

pub fn is_railway_complete(map: &RailMap) -> bool {
    connectivity_report(map).complete
}

pub fn element_needs_name(map: &RailMap, element: NamedRef) -> bool {
    match element {
        NamedRef::NamedLocation(_) | NamedRef::Concourse(_) => true,
        NamedRef::Track(id) => map
            .track(id)
            .is_some_and(|t| t.kind() == TrackKind::BridgeUnderpass || t.has_platform()),
    }
}

fn unnamed_elements(map: &RailMap) -> Vec<NamedRef> {
    let locations = map
        .named_locations()
        .map(|(id, _)| NamedRef::NamedLocation(id));
    let concourses = map.concourses().map(|(id, _)| NamedRef::Concourse(id));
    let tracks = map.tracks().map(|(id, _)| NamedRef::Track(id));
    locations
        .chain(concourses)
        .chain(tracks)
        .filter(|&element| element_needs_name(map, element) && !map.is_named(element))
        .collect()
}

pub fn check_all_tracks_connected(map: &RailMap) -> Result<bool, RailwayError> {
    let report = connectivity_report(map);
    if report.total == 0 {
        return Err(RailwayError::ZeroTrack);
    }
    Ok(report.connected)
}
