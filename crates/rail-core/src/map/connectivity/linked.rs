//! Which linked tracks have a partner, and which still need one.

use std::collections::BTreeSet;

use crate::map::{RailMap, TrackId};
use crate::track::TrackKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkedTrackPair {
    pub a: TrackId,
    pub b: TrackId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedTrackReport {
    pub total: usize,
    pub paired: usize,
    pub unpaired: usize,
    pub all_paired: bool,
    pub paired_pairs: Vec<LinkedTrackPair>,
    pub unpaired_tracks: Vec<TrackId>,
}

pub fn find_all_linked_tracks(map: &RailMap) -> Vec<TrackId> {
    map.tracks_of_kind(TrackKind::Linked)
        .map(|(id, _)| id)
        .collect()
}

pub fn find_unpaired_linked_tracks(map: &RailMap) -> Vec<TrackId> {
    let mut linked = find_all_linked_tracks(map);
    linked.retain(|&id| !map.is_linked(id));
    linked
}

pub fn linked_track_pairs(map: &RailMap) -> Vec<LinkedTrackPair> {
    // why: each pair is stored on both tracks, so this marks the partner already listed.
    let mut found = BTreeSet::new();
    map.tracks_of_kind(TrackKind::Linked)
        .filter_map(|(a, _)| {
            let b = map.linked_partner(a)?;
            let new = found.insert(a);
            found.insert(b);
            new.then_some(LinkedTrackPair { a, b })
        })
        .collect()
}

pub fn linked_track_report(map: &RailMap) -> LinkedTrackReport {
    let paired_pairs = linked_track_pairs(map);
    let unpaired_tracks = find_unpaired_linked_tracks(map);
    LinkedTrackReport {
        total: map.tracks_of_kind(TrackKind::Linked).count(),
        paired: paired_pairs.len() * 2,
        unpaired: unpaired_tracks.len(),
        all_paired: unpaired_tracks.is_empty(),
        paired_pairs,
        unpaired_tracks,
    }
}
