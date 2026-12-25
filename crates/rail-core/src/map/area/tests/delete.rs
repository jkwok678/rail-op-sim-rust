use std::time::{Duration, Instant};

use super::*;
use crate::map::connectivity::{collect_preferred_direction_issues, is_railway_complete};

/// A named station of four platforms on row 0, a concourse above, and a label two rows up.
fn station_map() -> (RailMap, TextId) {
    let mut map = new_map();
    platforms(&mut map, &[0, 1, 2, 3], 0);
    map.create_add_concourse(1, 1);
    let label = text(&mut map, 0.4, 2.3, "Alton");
    map.link_local_text(0, 0, label);
    assert_eq!(name_id_at(&map, 1, 1), Some(label));
    (map, label)
}

fn label_ids(map: &RailMap) -> Vec<TextId> {
    map.texts().map(|(id, _)| id).collect()
}

#[test]
fn one_area_from_any_two_corners() {
    for (x1, y1, x2, y2) in [(0, 1, 3, 5), (3, 5, 0, 1), (0, 5, 3, 1), (3, 1, 0, 5)] {
        let expected = MapArea {
            left: 0,
            bottom: 1,
            right: 3,
            top: 5,
        };
        assert_eq!(area(x1, y1, x2, y2), expected);
    }
}

#[test]
fn an_area_includes_every_edge_and_a_label_by_the_cell_it_is_drawn_in() {
    let area = area(-1, -1, 2, 1);
    assert!(area.contains(-1.0, -1.0) && area.contains(2.0, 1.0));
    assert!(!area.contains(3.0, 0.0) && !area.contains(0.0, -2.0));
    assert!(area.contains(2.4, 1.4));
    assert!(!area.contains(2.6, 0.0) && !area.contains(0.0, 1.6));
    // why: halves go up, at both ends.
    assert!(area.contains(-1.5, 0.0) && !area.contains(2.5, 0.0));
}

#[test]
fn deleting_a_cell_keeps_the_name_on_the_rest_of_a_station() {
    let (mut map, label) = station_map();
    assert!(delete_cell(&mut map, 0, 0));
    assert!(!map.has_track_at(0, 0));
    assert_eq!(name_id_at(&map, 1, 0), Some(label));
}

#[test]
fn the_name_goes_with_the_last_part() {
    let (mut map, label) = station_map();
    assert!(delete_cell(&mut map, 1, 1));
    assert_eq!(name_id_at(&map, 1, 0), Some(label));
    for x in [0, 1, 2] {
        delete_cell(&mut map, x, 0);
    }
    assert_eq!(label_ids(&map), [label]);
    delete_cell(&mut map, 3, 0);
    assert_eq!(label_ids(&map), []);
}

#[test]
fn deleting_a_cell_takes_a_named_location_and_its_track() {
    let mut map = new_map();
    straight(&mut map, 0, 0);
    map.create_add_named_location(0, 0);
    assert!(delete_cell(&mut map, 0, 0));
    assert!(!map.has_element_at(0, 0));
    assert_eq!(map.named_locations().count(), 0);
    assert!(!delete_cell(&mut map, 0, 0));
}

#[test]
fn delete_top_element_leaves_the_track_under_a_named_location() {
    let mut map = new_map();
    straight(&mut map, 0, 0);
    map.create_add_named_location(0, 0);
    assert!(delete_top_element(&mut map, 0, 0));
    assert!(map.has_track_at(0, 0));
    assert_eq!(map.named_locations().count(), 0);
}

#[test]
fn deletes_everything_inside_and_nothing_outside() {
    let mut map = new_map();
    for x in 0..5 {
        straight(&mut map, x, 0);
    }
    map.create_add_named_location(2, 0);
    map.create_add_named_location(2, 1);
    map.create_add_concourse(3, 1);
    map.add_parapet(ParapetType::Parapet1, 1, 1);
    map.add_parapet(ParapetType::Parapet1, 0, 1);

    delete_area(&mut map, area(1, 0, 3, 1));

    assert_eq!(map.total_track(), 2);
    assert!(map.has_track_at(0, 0) && map.has_track_at(4, 0));
    assert_eq!(map.named_locations().count(), 0);
    assert_eq!(map.concourses().count(), 0);
    assert_eq!(map.parapets().count(), 1);
}

#[test]
fn keeps_a_stations_name_while_part_of_it_is_left() {
    let (mut map, label) = station_map();
    delete_area(&mut map, area(0, 0, 2, 3));
    assert_eq!(name_id_at(&map, 3, 0), Some(label));
    assert_eq!(label_ids(&map), [label]);

    let (mut map, label) = station_map();
    delete_area(&mut map, area(1, 1, 1, 1));
    assert_eq!(map.concourses().count(), 0);
    assert_eq!(name_id_at(&map, 0, 0), Some(label));
}

#[test]
fn deletes_the_label_with_the_last_part_of_the_station() {
    let (mut map, _) = station_map();
    delete_area(&mut map, area(0, 0, 3, 1));
    assert_eq!(label_ids(&map), []);

    let (mut map, _) = station_map();
    delete_area(&mut map, area(0, 0, 1, 1));
    assert_eq!(label_ids(&map).len(), 1);
    delete_area(&mut map, area(2, 0, 3, 0));
    assert_eq!(label_ids(&map), []);
}

#[test]
fn deletes_the_name_of_a_bridge() {
    let mut map = new_map();
    add(
        &mut map,
        Subtype::BridgeUnderpass(BridgeUnderpassType::Bridge1),
        0,
        0,
    );
    let label = text(&mut map, 5.0, 5.0, "Footbridge");
    map.link_local_text(0, 0, label);
    delete_area(&mut map, area(0, 0, 0, 0));
    assert_eq!(label_ids(&map), []);
}

#[test]
fn deletes_a_free_label_by_the_cell_it_is_drawn_in() {
    let mut map = new_map();
    text(&mut map, 2.4, 1.4, "in");
    let outside = text(&mut map, 2.6, 1.0, "out");
    delete_area(&mut map, area(0, 0, 2, 1));
    assert_eq!(label_ids(&map), [outside]);
}

#[test]
fn unpairs_a_portal_whose_partner_is_outside() {
    let mut map = linked_line();
    let partner = track_id(&map, 0, 3);
    delete_area(&mut map, area(4, 0, 4, 0));
    assert!(!map.is_linked(partner));
    let linked: Vec<_> = map
        .tracks_of_kind(crate::track::TrackKind::Linked)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(linked, [partner]);
}

#[test]
fn works_on_thousands_of_pieces_quickly() {
    let started = Instant::now();
    let mut map = new_map();
    map.deferring_revalidation(|map| {
        for y in 0..40 {
            for x in 0..100 {
                straight(map, x, y);
                map.add_preferred_direction(track_id(map, x, y), 3, 5);
            }
        }
    });
    let whole = area(0, 0, 99, 39);
    let piece = copy_area(&map, whole, true);
    move_area(&mut map, whole, (1, 1), &piece).unwrap();
    allow_both_directions(&mut map, area(0, 0, 100, 40));
    delete_area(&mut map, area(0, 0, 100, 40));
    place_piece(&mut map, &piece, (0, 0)).unwrap();
    assert_eq!(map.total_track(), 4000);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(10), "{took:?}");
}

#[test]
fn an_area_of_a_million_empty_cells_changes_nothing() {
    let (mut map, _) = station_map();
    let ((), record) = map.recording(|map| delete_area(map, area(20, 20, 1_000_020, 1_000_020)));
    assert!(record.is_empty());
}

fn figures(map: &RailMap, x: i32) -> [f64; 4] {
    let t = track(map, x, 0);
    [
        t.main_speed,
        t.main_length,
        t.secondary_speed(),
        t.secondary_length(),
    ]
}

fn crossover_map() -> RailMap {
    let mut map = new_map();
    straight(&mut map, 0, 0);
    add(
        &mut map,
        Subtype::Crossover(CrossoverType::Crossover1),
        1,
        0,
    );
    straight(&mut map, 2, 0);
    map
}

#[test]
fn sets_values_on_both_rails_and_invents_no_second_one() {
    let mut map = crossover_map();
    let values = AreaValues {
        speed: Some(60.0),
        length: Some(250.0),
    };
    set_area_values(&mut map, area(0, 0, 1, 0), values);
    assert_eq!(figures(&map, 0), [60.0, 250.0, -1.0, -1.0]);
    assert_eq!(figures(&map, 1), [60.0, 250.0, 60.0, 250.0]);
    assert_eq!(figures(&map, 2)[..2], [200.0, 100.0]);
}

#[test]
fn leaves_what_is_blank() {
    for (speed, length, expected) in [
        (Some(60.0), None, [60.0, 100.0]),
        (None, Some(250.0), [200.0, 250.0]),
        (None, None, [200.0, 100.0]),
    ] {
        let mut map = crossover_map();
        set_area_values(&mut map, area(0, 0, 1, 0), AreaValues { speed, length });
        assert_eq!(figures(&map, 1)[..2], expected);
        assert_eq!(figures(&map, 1)[2..], expected);
    }
}

#[test]
fn directs_a_line_both_ways_and_undoes_to_nothing() {
    let mut map = linked_line();
    let before = map.to_serialized();
    let everywhere = area(0, 0, 100, 100);
    let ((), record) = map.recording(|map| allow_both_directions(map, everywhere));
    let after = map.to_serialized();
    assert!(map.tracks().all(|(_, t)| t.is_bidirectional()));
    assert!(is_railway_complete(&map));

    let again = map.put_back(record);
    assert_eq!(map.to_serialized(), before);
    map.put_back(again);
    assert_eq!(map.to_serialized(), after);

    let ((), record) = map.recording(|map| allow_both_directions(map, everywhere));
    assert!(record.is_empty());
}

#[test]
fn directs_both_ends_of_a_portal() {
    let mut map = linked_line();
    allow_both_directions(&mut map, area(4, 0, 4, 0));
    assert!(track(&map, 4, 0).is_bidirectional());
    assert!(track(&map, 0, 3).is_bidirectional());
    assert_eq!(collect_preferred_direction_issues(&map), []);
}

#[test]
fn leaves_no_broken_route_between_one_way_tracks_that_meet() {
    let mut map = new_map();
    add(
        &mut map,
        Subtype::Directed(DirectedType::DirectedRight),
        0,
        0,
    );
    add(
        &mut map,
        Subtype::Directed(DirectedType::DirectedLeft),
        1,
        0,
    );
    allow_both_directions(&mut map, area(0, 0, 1, 0));
    assert_eq!(collect_preferred_direction_issues(&map), []);
}

#[test]
fn covers_every_route_of_a_crossover_and_of_a_switch() {
    let mut map = new_map();
    add(
        &mut map,
        Subtype::Crossover(CrossoverType::Crossover1),
        0,
        0,
    );
    add(&mut map, Subtype::Switch(SwitchType::SwitchTight1), 5, 0);
    for x in [0, 5] {
        for dx in [-1, 1] {
            straight(&mut map, x + dx, 0);
        }
        for y in [-1, 1] {
            add(&mut map, Subtype::Straight(StraightType::StraightV), x, y);
        }
    }
    allow_both_directions(&mut map, area(0, 0, 5, 0));
    for x in [0, 5] {
        assert_eq!(track(&map, x, 0).preferred_directions().len(), 4);
        assert!(track(&map, x, 0).is_bidirectional());
    }
}

#[test]
fn leaves_one_way_track_one_way_and_track_outside_alone() {
    let mut map = new_map();
    straight(&mut map, -1, 0);
    straight(&mut map, 0, 0);
    add(
        &mut map,
        Subtype::Directed(DirectedType::DirectedRight),
        1,
        0,
    );
    straight(&mut map, 2, 0);
    allow_both_directions(&mut map, area(0, 0, 1, 0));
    assert!(track(&map, 0, 0).is_bidirectional());
    let pairs: Vec<_> = track(&map, 1, 0)
        .preferred_directions()
        .iter()
        .map(|p| (p.entry, p.exit))
        .collect();
    assert_eq!(pairs, [(3, 5)]);
    assert!(!track(&map, 2, 0).has_preferred_direction());
}
