use super::*;
use crate::map::connectivity::*;

/// LINKLEFT at 0 and LINKRIGHT at 16, paired or not.
fn portals(paired: bool) -> (RailMap, TrackId, TrackId) {
    let mut map = RailMap::new();
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    let b = linked(&mut map, LinkedType::LinkRight, 16, 0);
    if paired {
        assert!(map.connect_linked_tracks(a, b));
    }
    (map, a, b)
}

#[test]
fn finds_linked_tracks_and_no_other_kind() {
    assert_eq!(find_all_linked_tracks(&RailMap::new()), []);
    let (mut map, a, b) = portals(false);
    straight_h(&mut map, 32, 0);
    assert_eq!(find_all_linked_tracks(&map), [a, b]);
}

#[test]
fn finds_the_linked_tracks_with_no_partner() {
    assert_eq!(find_unpaired_linked_tracks(&RailMap::new()), []);
    let (map, a, b) = portals(false);
    assert_eq!(find_unpaired_linked_tracks(&map), [a, b]);
    let (mut map, ..) = portals(true);
    assert_eq!(find_unpaired_linked_tracks(&map), []);
    let up = linked(&mut map, LinkedType::LinkUp, 0, 16);
    assert_eq!(find_unpaired_linked_tracks(&map), [up]);
}

#[test]
fn lists_each_pair_once() {
    assert_eq!(linked_track_pairs(&RailMap::new()), []);
    assert_eq!(linked_track_pairs(&portals(false).0), []);
    let (mut map, a, b) = portals(true);
    assert_eq!(linked_track_pairs(&map), [LinkedTrackPair { a, b }]);
    linked(&mut map, LinkedType::LinkUp, 0, 16);
    linked(&mut map, LinkedType::LinkDown, 0, 32);
    assert_eq!(linked_track_pairs(&map), [LinkedTrackPair { a, b }]);
}

#[test]
fn reports_how_many_are_paired() {
    let counts = |map: &RailMap| {
        let r = linked_track_report(map);
        assert_eq!(r.paired_pairs.len() * 2, r.paired);
        assert_eq!(r.unpaired_tracks.len(), r.unpaired);
        (r.total, r.paired, r.unpaired, r.all_paired)
    };
    assert_eq!(counts(&RailMap::new()), (0, 0, 0, true));
    assert_eq!(counts(&portals(false).0), (2, 0, 2, false));
    let (mut map, ..) = portals(true);
    assert_eq!(counts(&map), (2, 2, 0, true));
    linked(&mut map, LinkedType::LinkUp, 0, 16);
    assert_eq!(counts(&map), (3, 2, 1, false));
}
