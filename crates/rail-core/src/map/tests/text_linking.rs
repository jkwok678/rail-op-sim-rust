use super::*;
use crate::elements::Text;
use crate::enums::{BridgeUnderpassType, Platform};

const BRIDGE: Subtype = Subtype::BridgeUnderpass(BridgeUnderpassType::Bridge1);

fn label(map: &mut RailMap, words: &str) -> TextId {
    map.add_text(Text::new(0.0, 0.0, words, font()))
}

#[test]
fn names_a_very_large_station_without_running_out_of_stack() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for x in 0..150 {
        for y in 0..150 {
            map.add_concourse(x, y);
        }
    }
    let text = label(&mut map, "Ayton");
    map.link_local_text(0, 0, text);
    assert!(map.concourses().all(|(_, c)| c.text == Some(text)));
}

#[test]
fn links_to_track_that_has_a_platform() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    map.add_platform(Platform::Up, 0, 0);
    let text = label(&mut map, "Platform A");
    map.link_local_text(0, 0, text);
    assert_eq!(name_at(&map, 0, 0), Some(text));
}

#[test]
fn does_not_link_to_track_without_a_platform() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    let text = label(&mut map, "Platform A");
    map.link_local_text(0, 0, text);
    assert_eq!(name_at(&map, 0, 0), None);
}

#[test]
fn goes_from_one_named_location_on_track_to_the_next() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for x in [0, 1, 2] {
        straight_h(&mut map, x, 0);
        map.create_add_named_location(x, 0);
    }
    let text = label(&mut map, "Goods loop");
    map.link_local_text(0, 0, text);
    let found: Vec<_> = map.named_locations().map(|(_, e)| e.text).collect();
    assert_eq!(found, [Some(text); 3]);
}

#[test]
fn goes_from_a_bridge_without_a_platform_to_the_station_it_touches() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add(&mut map, BRIDGE, 0, 0);
    map.create_add_concourse(1, 0);
    let text = label(&mut map, "Alton");
    map.link_local_text(0, 0, text);
    assert_eq!(name_at(&map, 1, 0), Some(text));
}

#[test]
fn links_to_a_concourse_and_to_a_named_location() {
    let mut map = RailMap::new();
    map.create_add_concourse(0, 0);
    map.create_add_named_location(100, 0);
    for x in [0, 100] {
        let text = label(&mut map, "City");
        map.link_local_text(x, 0, text);
        assert_eq!(name_at(&map, x, 0), Some(text));
    }
}

#[test]
fn linking_from_an_empty_cell_does_nothing() {
    let mut map = RailMap::new();
    let text = label(&mut map, "Orphan");
    map.link_local_text(999, 999, text);
    assert_eq!(texts(&map), 1);
}

#[test]
fn a_label_can_be_taken_off_everything() {
    let mut map = RailMap::new();
    let track = straight_h(&mut map, 0, 0);
    map.add_concourse(16, 0);
    let text = label(&mut map, "Platform A");
    map.set_name(NamedRef::Track(track), Some(text));
    map.set_name(map.named_element_at(16, 0).unwrap(), Some(text));
    map.delete_text_from_all_elements(text);
    assert_eq!(name_at(&map, 0, 0), None);
    assert_eq!(name_at(&map, 16, 0), None);
    map.delete_text_from_all_elements(text);
    assert_eq!(texts(&map), 1);
}

#[test]
fn an_accepted_name_replaces_the_old_one() {
    let mut map = RailMap::new();
    let text = label(&mut map, "Original");
    map.change_delete_text(text, "Updated Name", true);
    assert_eq!(map.text(text).unwrap().readable_text(), "Updated Name");
    assert_eq!(texts(&map), 1);
}

#[test]
fn an_empty_or_cancelled_name_deletes_the_label() {
    for (typed, ok) in [("New Name", false), ("", true), (" test", true)] {
        let mut map = RailMap::new();
        let track = straight_h(&mut map, 0, 0);
        map.add_platform(Platform::Up, 0, 0);
        let text = label(&mut map, "Platform A");
        map.set_name(NamedRef::Track(track), Some(text));
        map.change_delete_text(text, typed, ok);
        assert_eq!(texts(&map), 0, "{typed:?}");
        assert_eq!(name_at(&map, 0, 0), None);
    }
}

fn locations(cells: &[(i32, i32)]) -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for &(x, y) in cells {
        map.create_add_named_location(x, y);
    }
    map
}

#[test]
fn a_name_spreads_along_a_row_and_is_one_label() {
    let mut map = locations(&[(0, 0), (1, 0), (2, 0)]);
    let text = map.create_add_link_text(1, 0, "Station", true, font());
    for x in 0..3 {
        assert_eq!(name_at(&map, x, 0), text);
    }
    assert_eq!(texts(&map), 1);
}

#[test]
fn a_name_spreads_across_a_block() {
    let cells = [(0, 0), (1, 0), (0, 1), (1, 1)];
    let mut map = locations(&cells);
    let text = map.create_add_link_text(0, 0, "Depot", true, font());
    for (x, y) in cells {
        assert_eq!(name_at(&map, x, y), text);
    }
    assert_eq!(texts(&map), 1);
}

#[test]
fn deleting_a_shared_label_unnames_all_of_them() {
    let mut map = locations(&[(0, 0), (1, 0), (2, 0)]);
    let text = map.create_add_link_text(1, 0, "Ghost Town", true, font());
    map.change_delete_text(text.unwrap(), "", true);
    for x in 0..3 {
        assert_eq!(name_at(&map, x, 0), None);
    }
    assert_eq!(texts(&map), 0);
}

#[test]
fn editing_a_shared_label_renames_all_of_them() {
    let mut map = locations(&[(0, 0), (1, 0), (2, 0)]);
    let text = map.create_add_link_text(1, 0, "Old Name", true, font());
    map.change_delete_text(text.unwrap(), "New Name", true);
    for x in 0..3 {
        assert_eq!(name_at(&map, x, 0), text);
        assert_eq!(reading(&map, x, 0).as_deref(), Some("New Name"));
    }
    assert_eq!(texts(&map), 1);
}

#[test]
fn a_new_named_location_takes_the_name_beside_it() {
    let mut map = locations(&[(0, 0), (1, 0)]);
    let text = map.create_add_link_text(1, 0, "Hub", true, font());
    let naming = map.create_add_named_location(2, 0);
    assert_eq!(naming, Naming::Linked(text.unwrap()));
    assert_eq!(name_at(&map, 2, 0), text);
}

#[test]
fn a_name_does_not_spread_diagonally_or_across_a_gap() {
    let mut map = locations(&[(0, 0), (2, 0), (1, 1)]);
    map.create_add_link_text(0, 0, "Diagonal", true, font());
    assert!(name_at(&map, 0, 0).is_some());
    assert_eq!(name_at(&map, 2, 0), None);
    assert_eq!(name_at(&map, 1, 1), None);
}

/// Two rows of six straights, with platforms and shared labels as given.
fn two_rows(stations: &[(&str, &[(i32, i32)])]) -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for y in [0, 1] {
        for x in 0..6 {
            straight_h(&mut map, x, y);
        }
    }
    for &(name, cells) in stations {
        let text = label(&mut map, name);
        for &(x, y) in cells {
            let id = map.track_id_at(x, y).unwrap();
            map.set_platform1(id, true);
            map.set_name(NamedRef::Track(id), Some(text));
        }
    }
    map
}

#[test]
fn a_platform_joins_a_station_that_touches_it_on_two_sides() {
    let mut map = two_rows(&[("Ashfield", &[(1, 0), (2, 0), (1, 1)])]);
    map.add_platform(Platform::Up, 2, 1);
    for (x, y) in [(1, 0), (2, 0), (1, 1), (2, 1)] {
        assert_eq!(reading(&map, x, y).as_deref(), Some("Ashfield"));
    }
    assert_eq!(texts(&map), 1);
}

#[test]
fn a_middle_cell_keeps_its_name_when_it_gains_its_other_face() {
    let mut map = two_rows(&[("Ashfield", &[(1, 0), (2, 0), (3, 0)])]);
    assert_eq!(map.add_platform(Platform::Down, 2, 0), Naming::Unchanged);
    for x in [1, 2, 3] {
        assert_eq!(reading(&map, x, 0).as_deref(), Some("Ashfield"));
    }
}

#[test]
fn a_platform_keeps_its_own_name_beside_another_station() {
    let mut map = two_rows(&[("Ashfield", &[(1, 0)]), ("Barton", &[(2, 0)])]);
    map.add_platform(Platform::Down, 1, 0);
    assert_eq!(reading(&map, 1, 0).as_deref(), Some("Ashfield"));
}

#[test]
fn a_platform_between_two_stations_waits_to_be_told() {
    let mut map = two_rows(&[("Ashfield", &[(1, 0)]), ("Barton", &[(3, 0)])]);
    let Naming::Choose(choice) = map.add_platform(Platform::Up, 2, 0) else {
        panic!("a choice was expected");
    };
    let names: Vec<_> = choice.options.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["Barton", "Ashfield"]);
    assert_eq!(reading(&map, 2, 0), None);
    assert_eq!(reading(&map, 1, 0).as_deref(), Some("Ashfield"));
    assert_eq!(reading(&map, 3, 0).as_deref(), Some("Barton"));
    assert_eq!(texts(&map), 2);

    assert_eq!(choice.pick("Nowhere"), None);
    map.link_local_text(2, 0, choice.pick("Ashfield").unwrap());
    assert_eq!(reading(&map, 2, 0).as_deref(), Some("Ashfield"));
}

#[test]
fn of_two_labels_that_read_the_same_the_later_wins() {
    let mut map = two_rows(&[("Ashfield", &[(1, 0)]), ("Ashfield", &[(3, 0)])]);
    let left = name_at(&map, 1, 0);
    let Naming::Linked(chosen) = map.add_platform(Platform::Up, 2, 0) else {
        panic!("no choice was expected");
    };
    assert_eq!(Some(chosen), left);
}

#[test]
fn a_concourse_passes_its_name_to_an_unnamed_one_beside_it() {
    let mut map = RailMap::new();
    map.create_add_concourse(0, 0);
    map.create_add_concourse(16, 0);
    map.create_add_link_text(0, 0, "Ashfield", true, font());
    assert_eq!(reading(&map, 16, 0).as_deref(), Some("Ashfield"));
}

#[test]
fn a_concourse_gives_its_name_to_a_new_one() {
    let mut map = RailMap::new();
    map.create_add_concourse(0, 0);
    let text = map.create_add_link_text(0, 0, "Ashfield", true, font());
    map.create_add_concourse(16, 0);
    map.link_new_element_to_text(16, 0);
    assert_eq!(name_at(&map, 16, 0), text);
}

#[test]
fn a_concourse_passes_its_name_to_a_bridge() {
    let mut map = RailMap::new();
    map.create_add_concourse(0, 0);
    add(&mut map, BRIDGE, 16, 0);
    map.create_add_link_text(0, 0, "Ashfield", true, font());
    assert_eq!(reading(&map, 16, 0).as_deref(), Some("Ashfield"));
}
