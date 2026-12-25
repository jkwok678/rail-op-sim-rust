use super::*;
use crate::enums::{ExitType, StraightType};
use crate::map::connectivity::*;
use crate::track::PreferredDirection;

fn exit(map: &mut RailMap, subtype: ExitType, x: i32) -> TrackId {
    add(map, Subtype::Exit(subtype), x, 0)
}

fn pairs(map: &RailMap, id: TrackId) -> Vec<(u8, u8)> {
    map.track(id)
        .unwrap()
        .preferred_directions()
        .iter()
        .map(|p| (p.entry, p.exit))
        .collect()
}

#[test]
fn link_offsets_run_row_by_row_from_the_top_left() {
    assert_eq!(link_offset(0), Some((-1, 1)));
    assert_eq!(link_offset(5), Some((1, 0)));
    assert_eq!(link_offset(8), Some((1, -1)));
    assert_eq!(link_offset(9), None);
}

#[test]
fn deleting_a_middle_cell_prunes_its_neighbours() {
    let mut map = RailMap::new();
    let left = straight_h(&mut map, 0, 0);
    let middle = straight_h(&mut map, 16, 0);
    let right = straight_h(&mut map, 32, 0);
    for id in [left, middle, right] {
        assert!(map.add_preferred_direction(id, 3, 5));
    }
    map.delete_element(16, 0);
    assert_eq!(pairs(&map, left), []);
    assert_eq!(pairs(&map, right), []);
}

#[test]
fn prunes_a_pair_into_a_cell_that_does_not_link_back() {
    let mut map = RailMap::new();
    let left = straight_h(&mut map, 0, 0);
    add(&mut map, Subtype::Straight(StraightType::StraightV), 16, 0);
    assert!(map.add_preferred_direction(left, 3, 5));
    let pair = PreferredDirection { entry: 3, exit: 5 };
    assert_eq!(
        preferred_direction_issue(&map, left, pair),
        Some(PreferredDirectionIssueReason::NoNeighbor)
    );
    assert_eq!(revalidate_preferred_directions(&mut map), 1);
    assert_eq!(pairs(&map, left), []);
}

/// A straight, a portal, its partner and a straight.
fn through_portals() -> (RailMap, [TrackId; 4]) {
    let mut map = RailMap::new();
    let left = straight_h(&mut map, 0, 0);
    let west = linked(&mut map, LinkedType::LinkRight, 16, 0);
    let east = linked(&mut map, LinkedType::LinkLeft, 48, 0);
    let right = straight_h(&mut map, 64, 0);
    map.connect_linked_tracks(west, east);
    (map, [left, west, east, right])
}

#[test]
fn a_portal_is_left_through_its_mouth() {
    let (map, [left, west, east, _]) = through_portals();
    assert_eq!(portal_mouth_link(map.track(west).unwrap()), Some(5));
    assert_eq!(portal_mouth_link(map.track(left).unwrap()), None);
    assert_eq!(neighbor_through_link(&map, west, 5), Some(east));
    assert_eq!(neighbor_through_link(&map, west, 3), Some(left));
    let (west, east) = (map.track(west).unwrap(), map.track(east).unwrap());
    assert_eq!(expected_entry_on_neighbor(west, 5, east), Some(3));
    assert_eq!(expected_entry_on_neighbor(west, 3, east), Some(5));
}

#[test]
fn deleting_one_approach_also_drops_the_partner_mouth() {
    let (mut map, ids) = through_portals();
    for id in ids {
        assert!(map.add_preferred_direction(id, 3, 5));
    }
    assert_eq!(collect_preferred_direction_issues(&map).len(), 2);
    // why: the outer ends run off the railway, so only the portals' own pairs are sound.
    let [left, west, east, right] = ids;
    map.delete_element(0, 0);
    assert!(map.track(left).is_none());
    assert_eq!(pairs(&map, west), []);
    assert_eq!(pairs(&map, east), []);
    assert_eq!(pairs(&map, right), []);
}

#[test]
fn drops_both_portal_mouths_that_point_into_their_dead_ends() {
    let (mut map, [_, west, east, _]) = through_portals();
    assert!(map.add_preferred_direction(west, 3, 5));
    assert!(map.add_preferred_direction(east, 5, 3));
    assert!(!collect_preferred_direction_issues(&map).is_empty());
    assert_eq!(revalidate_preferred_directions(&mut map), 2);
    assert_eq!(pairs(&map, west), []);
    assert_eq!(pairs(&map, east), []);
}

fn between_exits() -> (RailMap, TrackId, TrackId) {
    let mut map = RailMap::new();
    exit(&mut map, ExitType::ExitLeft, -16);
    let a = straight_h(&mut map, 0, 0);
    let b = straight_h(&mut map, 16, 0);
    exit(&mut map, ExitType::ExitRight, 32);
    (map, a, b)
}

#[test]
fn flags_neighbours_that_contradict_without_pruning_them() {
    let (mut map, a, b) = between_exits();
    map.add_preferred_direction(a, 3, 5);
    map.add_preferred_direction(b, 5, 3);
    assert!(
        collect_preferred_direction_issues(&map)
            .iter()
            .any(|i| i.reason == PreferredDirectionIssueReason::NoContinuation)
    );
    assert_eq!(pairs(&map, a), [(3, 5)]);
    assert_eq!(pairs(&map, b), [(5, 3)]);
}

#[test]
fn lets_a_two_way_stretch_end_against_a_one_way_neighbour() {
    let (mut map, two_way, one_way) = between_exits();
    map.add_preferred_direction(two_way, 3, 5);
    map.add_preferred_direction(two_way, 5, 3);
    map.add_preferred_direction(one_way, 3, 5);
    assert_eq!(collect_preferred_direction_issues(&map), []);
    assert_eq!(revalidate_preferred_directions(&mut map), 0);
    assert_eq!(pairs(&map, two_way).len(), 2);
}

#[test]
fn an_offset_gives_the_link_that_points_there() {
    for link in (0..=8).filter(|&link| link != 4) {
        let (dx, dy) = link_offset(link).unwrap();
        assert_eq!(link_index_for_offset(dx, dy), Some(link));
    }
    for (dx, dy) in [(0, 0), (2, 0), (0, -2)] {
        assert_eq!(link_index_for_offset(dx, dy), None);
    }
}
