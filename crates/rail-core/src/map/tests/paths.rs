use super::*;
use crate::enums::{BufferType, CrossoverType, CurvedType, DirectedType, SwitchType};
use crate::map::connectivity::*;
use crate::track::TrackDirectionality;

const EITHER_WAY: PathOptions = PathOptions {
    respect_one_way: false,
};
const ONE_WAY: PathOptions = PathOptions {
    respect_one_way: true,
};

fn straight_v(map: &mut RailMap, x: i32, y: i32) -> TrackId {
    add(map, Subtype::Straight(StraightType::StraightV), x, y)
}

fn rising(map: &mut RailMap, x: i32, y: i32) -> TrackId {
    add(map, Subtype::Straight(StraightType::StraightRightUp), x, y)
}

fn switch(map: &mut RailMap, subtype: SwitchType) -> TrackId {
    add(map, Subtype::Switch(subtype), 0, 0)
}

fn directed(map: &mut RailMap, subtype: DirectedType, x: i32) -> TrackId {
    add(map, Subtype::Directed(subtype), x, 0)
}

fn pairs(map: &RailMap, id: TrackId) -> Vec<(u8, u8)> {
    let track = map.track(id).unwrap();
    let pairs = track.preferred_directions().iter();
    pairs.map(|p| (p.entry, p.exit)).collect()
}

fn path_length(map: &RailMap, from: TrackId, to: TrackId) -> Option<usize> {
    find_path_between(map, from, to, EITHER_WAY).map(|path| path.len())
}

fn set(map: &mut RailMap, from: TrackId, to: TrackId) -> Option<PreferredDirectionResult> {
    set_preferred_directions_along_path(map, from, to)
}

fn clear(map: &mut RailMap, from: TrackId, to: TrackId) -> Option<PreferredDirectionRemovalResult> {
    clear_preferred_directions_along_path(map, from, to)
}

/// Straights at x = 0, 16 and 32.
fn chain() -> (RailMap, [TrackId; 3]) {
    let mut map = RailMap::new();
    let ids = [0, 16, 32].map(|x| straight_h(&mut map, x, 0));
    (map, ids)
}

/// The chain, preferred left to right.
fn chain_right() -> (RailMap, [TrackId; 3]) {
    let (mut map, ids) = chain();
    set(&mut map, ids[0], ids[2]).unwrap();
    (map, ids)
}

/// Two straights a row apart that nothing joins.
fn apart() -> (RailMap, TrackId, TrackId) {
    let mut map = RailMap::new();
    let a = straight_h(&mut map, 0, 0);
    let b = straight_h(&mut map, 0, 32);
    (map, a, b)
}

#[test]
fn a_track_reaches_itself() {
    let (map, [start, ..]) = chain();
    let path = find_path_between(&map, start, start, EITHER_WAY);
    assert_eq!(path, Some(vec![start]));
}

#[test]
fn finds_the_way_along_a_line() {
    let (map, ids) = chain();
    let path = find_path_between(&map, ids[0], ids[2], EITHER_WAY);
    assert_eq!(path, Some(ids.to_vec()));
    assert_eq!(path_length(&map, ids[1], ids[0]), Some(2));
}

#[test]
fn runs_straight_through_points_rather_than_round_a_loop_as_short() {
    // row 1:              ╱(3,1)‾(4,1)╲
    // row 0: -(0) -(1) SW(2) -(3) -(4) SW(5) -(6)
    let mut map = RailMap::new();
    let [first, .., last] = [0, 1, 3, 4, 6].map(|gx| straight_h(&mut map, gx * 16, 0));
    add(&mut map, Subtype::Switch(SwitchType::Switch1), 32, 0);
    add(&mut map, Subtype::Switch(SwitchType::Switch2), 80, 0);
    add(&mut map, Subtype::Curved(CurvedType::Curve1), 48, 16);
    add(&mut map, Subtype::Curved(CurvedType::Curve2), 64, 16);
    for (from, to) in [(first, last), (last, first)] {
        let path = find_path_between(&map, from, to, EITHER_WAY).unwrap();
        assert_eq!(path.len(), 7);
        assert!(path.iter().all(|&id| map.track(id).unwrap().y == 0));
    }
}

#[test]
fn finds_no_way_between_tracks_that_are_not_joined() {
    let (map, a, b) = apart();
    assert_eq!(path_length(&map, a, b), None);
}

#[test]
fn assigns_every_track_of_a_line_ends_included() {
    let (mut map, ids) = chain();
    let result = set(&mut map, ids[0], ids[2]).unwrap();
    assert_eq!((result.path.len(), result.applied), (3, 3));
    for id in ids {
        assert_eq!(pairs(&map, id), [(3, 5)]);
    }
}

#[test]
fn assigning_both_ways_makes_track_two_way_with_no_repeats() {
    let (mut map, ids) = chain_right();
    set(&mut map, ids[2], ids[0]).unwrap();
    for id in ids {
        assert_eq!(pairs(&map, id), [(3, 5), (5, 3)]);
    }
    let again = set(&mut map, ids[0], ids[2]).unwrap();
    assert_eq!(pairs(&map, ids[1]).len(), 2);
    assert_eq!((again.applied, again.unassigned), (0, 3));
}

#[test]
fn an_end_on_a_curve_borrows_the_curves_other_link() {
    let mut map = RailMap::new();
    let curve = add(&mut map, Subtype::Curved(CurvedType::TightCurve1), 0, 0);
    let start = straight_h(&mut map, 16, 0);
    set(&mut map, start, curve).unwrap();
    assert_eq!(pairs(&map, curve), [(5, 7)]);
    assert_eq!(pairs(&map, start), [(5, 3)]);
}

#[test]
fn directs_a_buffer_into_its_dead_end() {
    let mut map = RailMap::new();
    let start = straight_h(&mut map, 0, 0);
    let middle = straight_h(&mut map, 16, 0);
    let buffer = add(&mut map, Subtype::Buffer(BufferType::BufferRight), 32, 0);
    set(&mut map, start, buffer).unwrap();
    for id in [start, middle, buffer] {
        assert_eq!(pairs(&map, id), [(3, 5)]);
    }
}

#[test]
fn assigns_a_switch_on_the_way_and_at_a_trailing_end() {
    let mut map = RailMap::new();
    let points = switch(&mut map, SwitchType::SwitchTight1);
    let left = straight_h(&mut map, -16, 0);
    let right = straight_h(&mut map, 16, 0);
    set(&mut map, left, right).unwrap();
    assert_eq!(pairs(&map, points), [(3, 5)]);

    let mut map = RailMap::new();
    let points = switch(&mut map, SwitchType::SwitchTight1);
    let start = straight_h(&mut map, 16, 0);
    set(&mut map, start, points).unwrap();
    assert_eq!(pairs(&map, points), [(5, 3)]);
    assert_eq!(pairs(&map, start), [(5, 3)]);
}

#[test]
fn assigns_a_trailing_spur_through_its_only_way_on() {
    let mut map = RailMap::new();
    let points = switch(&mut map, SwitchType::SwitchTight1);
    let start = straight_v(&mut map, 0, 16);
    let result = set(&mut map, start, points).unwrap();
    assert_eq!(pairs(&map, points), [(1, 3)]);
    assert_eq!((result.applied, result.unassigned), (2, 0));
}

#[test]
fn refuses_to_end_on_a_facing_switch_and_writes_nothing() {
    for subtype in [SwitchType::SwitchTight1, SwitchType::Switch1] {
        let mut map = RailMap::new();
        let points = switch(&mut map, subtype);
        let start = straight_h(&mut map, -16, 0);
        let result = set(&mut map, start, points).unwrap();
        assert_eq!(pairs(&map, points), []);
        assert_eq!(pairs(&map, start), []);
        assert_eq!(result.applied, 0);
        assert!(result.facing_switch_endpoint);
    }
}

#[test]
fn assigns_a_diverging_leg_that_trails_into_a_switch() {
    let mut map = RailMap::new();
    let points = switch(&mut map, SwitchType::Switch1);
    let spur = rising(&mut map, 16, 16);
    let result = set(&mut map, spur, points).unwrap();
    assert_eq!(pairs(&map, points), [(2, 3)]);
    assert_eq!(result.unassigned, 0);
}

#[test]
fn assigns_nothing_between_tracks_that_are_not_joined() {
    let (mut map, a, b) = apart();
    assert_eq!(set(&mut map, a, b), None);
    assert_eq!(pairs(&map, a), []);
    assert_eq!(pairs(&map, b), []);
}

#[test]
fn assigns_nothing_from_a_track_to_itself() {
    let (mut map, [track, ..]) = chain();
    let result = set(&mut map, track, track).unwrap();
    assert_eq!((result.path, result.applied), (vec![track], 0));
    assert!(!result.facing_switch_endpoint);
    assert_eq!(pairs(&map, track), []);
}

#[test]
fn assigns_through_a_pair_of_portals() {
    let mut map = RailMap::new();
    let left = straight_h(&mut map, 0, 0);
    let west = linked(&mut map, LinkedType::LinkRight, 16, 0);
    let east = linked(&mut map, LinkedType::LinkLeft, 48, 0);
    let right = straight_h(&mut map, 64, 0);
    map.connect_linked_tracks(west, east);
    let result = set(&mut map, left, right).unwrap();
    assert_eq!(result.path, [left, west, east, right]);
    assert_eq!(result.applied, 4);
    assert_eq!(pairs(&map, west), [(3, 5)]);
    assert_eq!(pairs(&map, east), [(3, 5)]);
}

#[test]
fn leaves_a_portal_at_the_end_unset() {
    let mut map = RailMap::new();
    let start = straight_h(&mut map, 0, 0);
    let portal = linked(&mut map, LinkedType::LinkRight, 16, 0);
    let result = set(&mut map, start, portal).unwrap();
    assert_eq!(result.applied, 1);
    assert_eq!(pairs(&map, start), [(3, 5)]);
    assert_eq!(pairs(&map, portal), []);
}

#[test]
fn clears_what_was_assigned_from_either_end() {
    for flip in [false, true] {
        let (mut map, ids) = chain_right();
        let (from, to) = if flip {
            (ids[2], ids[0])
        } else {
            (ids[0], ids[2])
        };
        let result = clear(&mut map, from, to).unwrap();
        assert_eq!(result.path.len(), 3);
        assert_eq!((result.removed, result.untouched), (3, 0));
        for id in ids {
            assert_eq!(pairs(&map, id), []);
        }
    }
}

#[test]
fn clears_both_ways_of_a_two_way_route() {
    let (mut map, ids) = chain_right();
    set(&mut map, ids[2], ids[0]).unwrap();
    assert_eq!(clear(&mut map, ids[0], ids[2]).unwrap().removed, 3);
    for id in ids {
        let track = map.track(id).unwrap();
        assert_eq!(track.directionality(), TrackDirectionality::None);
    }
}

#[test]
fn says_when_there_was_nothing_to_clear() {
    let (mut map, ids) = chain();
    let result = clear(&mut map, ids[0], ids[1]).unwrap();
    assert_eq!((result.removed, result.untouched), (0, 2));
}

#[test]
fn clearing_one_way_through_a_switch_leaves_the_other() {
    let mut map = RailMap::new();
    let points = switch(&mut map, SwitchType::SwitchTight1);
    let left = straight_h(&mut map, -16, 0);
    let right = straight_h(&mut map, 16, 0);
    let top = straight_v(&mut map, 0, 16);
    set(&mut map, left, right).unwrap();
    set(&mut map, left, top).unwrap();
    assert_eq!(pairs(&map, points).len(), 2);
    clear(&mut map, left, right).unwrap();
    assert_eq!(pairs(&map, points), [(3, 1)]);
    assert_eq!(pairs(&map, right), []);
}

#[test]
fn clears_nothing_between_tracks_not_joined_or_from_one_to_itself() {
    let (mut map, a, b) = apart();
    map.add_preferred_direction(a, 3, 5);
    assert_eq!(clear(&mut map, a, b), None);
    let result = clear(&mut map, a, a).unwrap();
    assert_eq!((result.path, result.removed), (vec![a], 0));
    assert_eq!(pairs(&map, a), [(3, 5)]);
}

#[test]
fn goes_straight_over_a_crossover_but_does_not_turn_on_it() {
    let mut map = RailMap::new();
    let centre = add(
        &mut map,
        Subtype::Crossover(CrossoverType::Crossover1),
        0,
        0,
    );
    let left = straight_h(&mut map, -16, 0);
    let right = straight_h(&mut map, 16, 0);
    let above = straight_v(&mut map, 0, 16);
    straight_v(&mut map, 0, -16);
    assert_eq!(path_length(&map, left, right), Some(3));
    assert_eq!(path_length(&map, left, above), None);
    assert!(!map.add_preferred_direction(centre, 3, 1));
    assert!(map.add_preferred_direction(centre, 3, 5));
    assert_eq!(pairs(&map, centre), [(3, 5)]);
}

#[test]
fn directions_respect_a_one_way_arrow_and_sections_do_not() {
    let mut map = RailMap::new();
    let left = straight_h(&mut map, 0, 0);
    let arrow = directed(&mut map, DirectedType::DirectedRight, 16);
    let right = straight_h(&mut map, 32, 0);
    assert_eq!(set(&mut map, left, right).unwrap().applied, 3);
    assert_eq!(set(&mut map, right, left), None);
    assert_eq!(pairs(&map, arrow), [(3, 5)]);
    assert!(!map.add_preferred_direction(arrow, 5, 3));

    assert_eq!(path_length(&map, right, left), Some(3));
    assert_eq!(find_path_between(&map, right, left, ONE_WAY), None);
}

#[test]
fn needs_the_neighbour_to_link_back() {
    let mut map = RailMap::new();
    let across = straight_h(&mut map, 0, 0);
    let up = straight_v(&mut map, 16, 0);
    assert_eq!(path_length(&map, across, up), None);
    assert_eq!(set(&mut map, across, up), None);
    assert_eq!(pairs(&map, across), []);
}

#[test]
fn does_not_leave_or_reach_a_one_way_track_against_its_arrow() {
    for (subtype, leaving) in [
        (DirectedType::DirectedRight, true),
        (DirectedType::DirectedLeft, false),
    ] {
        let mut map = RailMap::new();
        let arrow = directed(&mut map, subtype, 0);
        let left = straight_h(&mut map, -16, 0);
        let (from, to) = if leaving {
            (arrow, left)
        } else {
            (left, arrow)
        };
        assert_eq!(find_path_between(&map, from, to, ONE_WAY), None);
        assert_eq!(set(&mut map, from, to), None);
        assert_eq!(pairs(&map, left), []);
        assert_eq!(pairs(&map, arrow), []);
        assert_eq!(path_length(&map, from, to), Some(2));
    }
}

#[test]
fn tight_switches_route_only_along_the_curve_they_have() {
    for (subtype, from_left) in [
        (SwitchType::SwitchTight1, true),
        (SwitchType::SwitchTight2, false),
    ] {
        let mut map = RailMap::new();
        let points = switch(&mut map, subtype);
        let left = straight_h(&mut map, -16, 0);
        let right = straight_h(&mut map, 16, 0);
        let top = straight_v(&mut map, 0, 16);
        assert_eq!(path_length(&map, left, right), Some(3));
        let curve = |ok: bool| ok.then_some(3);
        assert_eq!(path_length(&map, left, top), curve(from_left));
        assert_eq!(path_length(&map, right, top), curve(!from_left));
        assert_eq!(map.add_preferred_direction(points, 3, 1), from_left);
        assert_eq!(map.add_preferred_direction(points, 5, 1), !from_left);
    }
}

#[test]
fn a_split_switch_joins_its_stem_to_each_branch_but_not_branch_to_branch() {
    let mut map = RailMap::new();
    let points = switch(&mut map, SwitchType::SwitchSplit3);
    let left = straight_h(&mut map, -16, 0);
    let stem = rising(&mut map, 16, 16);
    let bottom = straight_v(&mut map, 0, -16);
    assert_eq!(path_length(&map, stem, left), Some(3));
    assert_eq!(path_length(&map, stem, bottom), Some(3));
    assert_eq!(path_length(&map, left, bottom), None);

    // why: trailing on a branch leaves only the stem to go to, as 3↔7 is not a rail.
    let trail = set(&mut map, left, points).unwrap();
    assert!(!trail.facing_switch_endpoint);
    assert_eq!(trail.applied, 2);
    assert_eq!(pairs(&map, points), [(3, 2)]);
    assert!(!map.add_preferred_direction(points, 3, 7));
}
