use super::*;
use crate::elements::{Font, Text};
use crate::enums::{ExitType, Platform, StraightType};
use crate::track::{Subtype, TrackData};

const CELL: i32 = 16;

fn cell(gx: i32, gy: i32) -> Cell {
    Cell { gx, gy }
}

fn put(map: &mut RailMap, subtype: Subtype, gx: i32, gy: i32) {
    map.add_track(TrackData::new(subtype), gx * CELL, gy * CELL)
        .unwrap();
}

fn label(map: &mut RailMap, gx: i32, gy: i32, name: &str) -> TextId {
    let (x, y) = (f64::from(gx * CELL), f64::from(gy * CELL));
    map.add_text(Text::new(x, y, name, Font::new("sans-serif", 12.0)))
}

fn name_tracks(map: &mut RailMap, gxs: &[i32], name: &str) {
    let text = label(map, gxs[0], 0, name);
    for gx in gxs {
        let id = map.track_id_at(gx * CELL, 0).unwrap();
        assert!(map.set_name(NamedRef::Track(id), Some(text)));
    }
}

/// An exit at (-1, 0) to an exit at (5, 0), with platforms named Ashfield at (1, 0) and Barton at (3, 0).
fn railway() -> RailMap {
    let mut map = RailMap::new();
    put(&mut map, Subtype::Exit(ExitType::ExitLeft), -1, 0);
    for gx in 0..=4 {
        put(&mut map, Subtype::Straight(StraightType::StraightH), gx, 0);
    }
    put(&mut map, Subtype::Exit(ExitType::ExitRight), 5, 0);
    map.add_platform(Platform::Up, CELL, 0);
    map.add_platform(Platform::Up, 3 * CELL, 0);
    name_tracks(&mut map, &[1], "Ashfield");
    name_tracks(&mut map, &[3], "Barton");
    map
}

#[test]
fn scales_a_cell_by_the_maps_image_size() {
    let map = RailMap::new();
    assert_eq!(
        cell_to_location(&map, cell(3, -2)),
        Some((3 * CELL, -2 * CELL))
    );
    assert_eq!(location_to_cell(&map, 3 * CELL, -2 * CELL), cell(3, -2));
}

#[test]
fn a_cell_is_its_own_location_at_a_scale_of_one() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    assert_eq!(cell_to_location(&map, cell(7, 4)), Some((7, 4)));
    assert_eq!(location_to_cell(&map, 7, 4), cell(7, 4));
}

#[test]
fn a_cell_past_the_edge_of_the_map_has_no_location() {
    let map = RailMap::new();
    assert_eq!(cell_to_location(&map, cell(i32::MAX, 0)), None);
    assert_eq!(track_at_cell(&map, cell(i32::MAX, 0)), None);
}

#[test]
fn finds_the_track_in_a_cell() {
    let map = railway();
    let found = track_at_cell(&map, cell(1, 0)).and_then(|id| map.track(id));
    assert_eq!(found.map(|t| t.x), Some(CELL));
    assert_eq!(track_at_cell(&map, cell(9, 9)), None);
}

#[test]
fn names_a_cell_and_says_whether_it_is_an_exit() {
    let mut map = railway();
    name_tracks(&mut map, &[5], "Southgate");
    let at = |gx| {
        let info = describe_cell(&map, cell(gx, 0));
        (info.name, info.is_exit)
    };
    assert_eq!(at(1), (Some("Ashfield".to_owned()), false));
    assert_eq!(at(5), (Some("Southgate".to_owned()), true));
    assert_eq!(at(-1), (None, true));
    assert_eq!(at(99), (None, false));
}

#[test]
fn lists_the_platform_labels_sorted_and_once_each() {
    assert_eq!(location_names(&railway()), ["Ashfield", "Barton"]);
}

#[test]
fn sorts_names_as_a_reader_does() {
    let mut map = railway();
    name_tracks(&mut map, &[1], "Éast");
    name_tracks(&mut map, &[3], "ashfield");
    map.add_platform(Platform::Up, 2 * CELL, 0);
    name_tracks(&mut map, &[2], "Foxton");
    assert_eq!(location_names(&map), ["ashfield", "Éast", "Foxton"]);
}

#[test]
fn counts_two_platforms_sharing_one_label_as_a_single_location() {
    let mut map = railway();
    map.add_platform(Platform::Up, 2 * CELL, 0);
    name_tracks(&mut map, &[1, 2], "Ashfield");
    name_tracks(&mut map, &[3], "Barton");
    assert_eq!(location_names(&map), ["Ashfield", "Barton"]);
}

#[test]
fn includes_a_named_location() {
    let mut map = railway();
    let block = map.add_named_location(0, 2 * CELL).unwrap();
    let text = label(&mut map, 0, 2, "Carlow Yard");
    map.set_name(NamedRef::NamedLocation(block), Some(text));
    assert_eq!(location_names(&map), ["Ashfield", "Barton", "Carlow Yard"]);
}

#[test]
fn leaves_out_a_label_on_plain_track() {
    let mut map = railway();
    name_tracks(&mut map, &[4], "Nowhere In Particular");
    assert_eq!(location_names(&map), ["Ashfield", "Barton"]);
    let plain = track_at_cell(&map, cell(4, 0)).unwrap();
    assert_eq!(track_location(&map, plain), None);
}

#[test]
fn a_blank_label_gives_way_to_the_named_location_on_the_track() {
    let mut map = railway();
    name_tracks(&mut map, &[4], " \u{feff}");
    let block = map.add_named_location(4 * CELL, 0).unwrap();
    let text = label(&mut map, 4, 0, " Junction ");
    map.set_name(NamedRef::NamedLocation(block), Some(text));
    let track = track_at_cell(&map, cell(4, 0)).unwrap();
    assert_eq!(track_location(&map, track), Some("Junction"));
}

#[test]
fn a_railway_with_nothing_named_has_no_locations() {
    let mut map = RailMap::new();
    put(&mut map, Subtype::Straight(StraightType::StraightH), 0, 0);
    assert_eq!(location_names(&map), Vec::<String>::new());
}

#[test]
fn exits_are_cells_and_not_element_coordinates() {
    assert_eq!(exit_cells(&railway()), [cell(-1, 0), cell(5, 0)]);
}

#[test]
fn a_train_can_start_on_the_running_line_but_not_an_exit_or_a_crossing() {
    let mut map = railway();
    let line = |last| (0..=last).map(|gx| cell(gx, 0)).collect::<Vec<_>>();
    assert_eq!(startable_cells(&map), line(4));
    map.add_level_crossing(4 * CELL, 0);
    assert_eq!(startable_cells(&map), line(3));
}
