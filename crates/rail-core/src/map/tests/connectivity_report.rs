use super::*;
use crate::enums::{CurvedType, ExitType, Platform, SwitchType};
use crate::error::RailwayError;
use crate::map::connectivity::*;

fn exit(map: &mut RailMap, subtype: ExitType, x: i32, y: i32) -> TrackId {
    add(map, Subtype::Exit(subtype), x, y)
}

fn straight_v(map: &mut RailMap, x: i32, y: i32) {
    add(map, Subtype::Straight(StraightType::StraightV), x, y);
}

/// Two straights between two exits, from x = -16 to 32.
fn joined_line() -> (RailMap, TrackId, TrackId) {
    let mut map = RailMap::new();
    let left = exit(&mut map, ExitType::ExitLeft, -16, 0);
    straight_h(&mut map, 0, 0);
    straight_h(&mut map, 16, 0);
    let right = exit(&mut map, ExitType::ExitRight, 32, 0);
    (map, left, right)
}

fn complete_line() -> RailMap {
    let (mut map, left, right) = joined_line();
    set_preferred_directions_along_path(&mut map, left, right).unwrap();
    assert!(is_railway_complete(&map));
    map
}

fn connected(map: &RailMap) -> bool {
    check_all_tracks_connected(map).unwrap()
}

#[test]
fn an_empty_map_has_no_tracks_to_connect() {
    let problem = check_all_tracks_connected(&RailMap::new()).unwrap_err();
    assert_eq!(problem, RailwayError::ZeroTrack);
    assert_eq!(problem.to_string(), "There are zero tracks stored.");
}

#[test]
fn track_with_an_open_end_is_not_connected() {
    let mut single = RailMap::new();
    straight_h(&mut single, 0, 0);
    assert!(!connected(&single));
    for (x, y) in [(32, 0), (0, 16)] {
        let mut map = single.clone();
        straight_h(&mut map, x, y);
        assert!(!connected(&map));
    }
}

#[test]
fn a_line_between_exits_is_connected() {
    assert!(connected(&joined_line().0));

    let mut vertical = RailMap::new();
    exit(&mut vertical, ExitType::ExitDown, 0, -16);
    straight_v(&mut vertical, 0, 0);
    straight_v(&mut vertical, 0, 16);
    exit(&mut vertical, ExitType::ExitUp, 0, 32);
    assert!(connected(&vertical));

    let mut curved = RailMap::new();
    exit(&mut curved, ExitType::ExitDown, 0, -16);
    add(&mut curved, Subtype::Curved(CurvedType::TightCurve1), 0, 0);
    straight_h(&mut curved, 16, 0);
    exit(&mut curved, ExitType::ExitRight, 32, 0);
    assert!(connected(&curved));
}

#[test]
fn a_switch_needs_all_three_ends_joined() {
    let mut map = RailMap::new();
    add(&mut map, Subtype::Switch(SwitchType::SwitchTight1), 0, 0);
    exit(&mut map, ExitType::ExitLeft, -16, 0);
    exit(&mut map, ExitType::ExitRight, 16, 0);
    assert!(!connected(&map));
    exit(&mut map, ExitType::ExitUp, 0, 16);
    assert!(connected(&map));
}

#[test]
fn an_empty_map_reports_no_faults() {
    let report = connectivity_report(&RailMap::new());
    let expected = ConnectivityReport {
        total: 0,
        connected: false,
        complete: false,
        dangling: Vec::new(),
        unpaired_linked: Vec::new(),
        unnamed: Vec::new(),
        undirected: Vec::new(),
        broken_routes: Vec::new(),
    };
    assert_eq!(report, expected);
    assert!(!is_railway_complete(&RailMap::new()));
}

#[test]
fn a_joined_railway_is_not_complete_until_directed() {
    let (mut map, left, right) = joined_line();
    let report = connectivity_report(&map);
    assert!(report.connected && !report.complete);
    assert_eq!(report.total, 4);
    assert_eq!(report.dangling, []);
    assert_eq!(report.undirected.len(), 4);

    set_preferred_directions_along_path(&mut map, left, right).unwrap();
    let directed = connectivity_report(&map);
    assert!(directed.connected && directed.complete);
    assert_eq!(directed.undirected, []);
}

#[test]
fn names_every_track_with_an_open_end() {
    let mut map = RailMap::new();
    let left = straight_h(&mut map, 0, 0);
    let right = straight_h(&mut map, 16, 0);
    let open = |track, link| DanglingLink {
        track,
        links: vec![link],
    };
    let report = connectivity_report(&map);
    assert!(!report.connected);
    assert_eq!(report.dangling, [open(left, 3), open(right, 5)]);
}

#[test]
fn reports_an_unpaired_portal_apart_from_open_ends() {
    let mut map = complete_line();
    let portal = linked(&mut map, LinkedType::LinkRight, 96, 96);
    let report = connectivity_report(&map);
    assert!(!report.connected && !report.complete);
    assert_eq!(report.unpaired_linked, [portal]);
}

#[test]
fn does_not_treat_occupancy_as_a_join() {
    let mut map = RailMap::new();
    exit(&mut map, ExitType::ExitLeft, -16, 0);
    let across = straight_h(&mut map, 0, 0);
    straight_v(&mut map, 16, 0);
    exit(&mut map, ExitType::ExitUp, 16, 16);
    exit(&mut map, ExitType::ExitDown, 16, -16);
    let report = connectivity_report(&map);
    assert!(!report.connected);
    let open = report.dangling.iter().find(|d| d.track == across);
    assert_eq!(open.map(|d| d.links.as_slice()), Some([5].as_slice()));
}

#[test]
fn an_unnamed_location_keeps_the_railway_incomplete() {
    let mut map = complete_line();
    let block = NamedRef::NamedLocation(map.add_named_location(0, 32).unwrap());
    let report = connectivity_report(&map);
    assert!(report.connected && !report.complete);
    assert_eq!(report.unnamed, [block]);

    let text = map.create_add_text(0.0, 32.0, "Depot", font());
    map.set_name(block, Some(text));
    assert!(is_railway_complete(&map));
}

#[test]
fn an_unnamed_platform_keeps_the_railway_incomplete() {
    let mut map = complete_line();
    let track = NamedRef::Track(map.track_id_at(0, 0).unwrap());
    assert!(!element_needs_name(&map, track));
    map.add_platform(Platform::Up, 0, 0);
    assert!(element_needs_name(&map, track));
    assert!(!is_railway_complete(&map));

    let text = map.create_add_text(0.0, 0.0, "Platform 1", font());
    map.set_name(track, Some(text));
    assert!(is_railway_complete(&map));
}
