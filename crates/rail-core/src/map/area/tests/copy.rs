use super::*;

const EVERYTHING: (i32, i32, i32, i32) = (0, -1, 9, 3);

fn everything() -> MapArea {
    let (a, b, c, d) = EVERYTHING;
    area(a, b, c, d)
}

fn xs<const N: usize>(map: &RailMap, xs: [i32; N], y: i32) -> [Option<String>; N] {
    xs.map(|x| name_at(map, x, y))
}

fn all<const N: usize>(name: &str) -> [Option<String>; N] {
    std::array::from_fn(|_| Some(name.to_owned()))
}

fn sorted_labels(map: &RailMap) -> Vec<String> {
    let mut all = labels(map);
    all.sort();
    all
}

fn readings(piece: &MapPiece) -> Vec<&str> {
    piece
        .contents
        .texts
        .iter()
        .map(|t| t.readable_text.as_str())
        .collect()
}

fn drop_directions(contents: &mut SerializedMap) {
    for track in &mut contents.tracks {
        track.preferred_directions = None;
    }
}

#[test]
fn measures_a_piece_from_the_bottom_left_cell_of_the_area() {
    let piece = copy_area(&busy_map(), area(6, -1, 8, 1), true);
    assert_eq!((piece.width, piece.height), (3, 3));
    let mut cells: Vec<_> = piece.contents.tracks.iter().map(|t| (t.x, t.y)).collect();
    cells.sort();
    assert_eq!(cells, [(0, 1), (1, 1), (2, 1)]);
    let mut texts: Vec<_> = piece
        .contents
        .texts
        .iter()
        .map(|t| (t.readable_text.as_str(), t.x, t.y))
        .collect();
    texts.sort_by(|a, b| a.0.cmp(b.0));
    assert_eq!(texts, [("Siding", 2.0, 0.0), ("note", 0.5, 2.25)]);
}

#[test]
fn copying_leaves_the_map_alone_and_shares_nothing_with_it() {
    let mut map = busy_map();
    let before = map.to_serialized();
    let piece = copy_area(&map, everything(), true);
    let copied = piece.clone();
    assert_eq!(map.to_serialized(), before);

    let id = track_id(&map, 1, 0);
    map.set_platform1(id, false);
    let signal = track_id(&map, 5, 0);
    map.set_aspect(signal, crate::track::SignalAspect::FourAspect);
    assert_eq!(piece, copied);
}

#[test]
fn a_piece_passes_the_file_checks() {
    for names in [true, false] {
        let contents = copy_area(&busy_map(), area(2, 0, 7, 3), names).contents;
        let written = serde_json::to_string(&contents).unwrap();
        assert_eq!(SerializedMap::parse(&written).unwrap(), contents);
    }
}

#[test]
fn takes_a_stations_label_wherever_it_lies() {
    let mut map = new_map();
    station_at(&mut map, &[0, 1], 0, "Alton", (9.0, 9.0));
    let within = area(0, 0, 1, 0);
    assert_eq!(readings(&copy_area(&map, within, true)), ["Alton"]);
    assert!(copy_area(&map, within, false).contents.texts.is_empty());

    text(&mut map, 8.0, 9.0, "free");
    for names in [true, false] {
        let piece = copy_area(&map, area(8, 8, 10, 10), names);
        assert_eq!(readings(&piece), ["free"]);
    }
}

#[test]
fn moving_an_area_nowhere_gives_the_same_map() {
    for from in [
        everything(),
        area(3, 0, 6, 1),
        area(2, 0, 3, 0),
        area(2, 2, 3, 3),
        area(8, 0, 8, 0),
        area(20, 20, 30, 30),
    ] {
        let mut map = busy_map();
        let before = unordered(&map.to_serialized());
        let piece = copy_area(&map, from, true);
        move_area(&mut map, from, (from.left, from.bottom), &piece).unwrap();
        assert_eq!(unordered(&map.to_serialized()), before, "{from:?}");
    }
}

#[test]
fn moving_keeps_everything_but_directions_at_the_open_edges() {
    let mut map = busy_map();
    let from = area(1, -1, 8, 3);
    let mut original = copy_area(&map, from, true);
    move_area(&mut map, from, (21, 9), &original).unwrap();

    let moved = copy_area(&map, area(21, 9, 28, 13), true);
    let directions = [21, 22, 27, 28].map(|x| track(&map, x, 10).preferred_directions().len());
    assert_eq!(directions, [0, 1, 1, 0]);
    for track in &mut original.contents.tracks {
        if track.x == 0 || track.x == 7 {
            track.preferred_directions = None;
        }
    }
    assert_eq!(unordered(&moved.contents), unordered(&original.contents));
    assert_eq!(map.total_track(), 10);
}

#[test]
fn moves_onto_part_of_itself() {
    let mut map = busy_map();
    let from = area(1, 0, 8, 3);
    let mut original = copy_area(&map, from, true);
    move_area(&mut map, from, (3, 1), &original).unwrap();
    let mut moved = copy_area(&map, area(3, 1, 10, 4), true);
    drop_directions(&mut original.contents);
    drop_directions(&mut moved.contents);
    assert_eq!(unordered(&moved.contents), unordered(&original.contents));
    assert_eq!(map.total_track(), 10);
}

#[test]
fn takes_the_name_with_part_of_a_station_and_off_the_rest() {
    let mut map = new_map();
    station(&mut map, &[0, 1, 2, 3], 0, "Alton");
    let from = area(2, 0, 3, 0);
    let piece = copy_area(&map, from, true);
    move_area(&mut map, from, (10, 10), &piece).unwrap();
    assert_eq!(xs(&map, [0, 1], 0), [None, None]);
    assert_eq!(xs(&map, [10, 11], 10), all("Alton"));
    assert_eq!(labels(&map), ["Alton"]);
    assert_eq!(map.texts().next().unwrap().1.location_x(), 8.0);
}

#[test]
fn keeps_one_name_when_the_part_moved_still_touches_the_rest() {
    let mut map = new_map();
    station(&mut map, &[0, 1, 2, 3], 0, "Alton");
    let from = area(2, 0, 3, 0);
    let piece = copy_area(&map, from, true);
    move_area(&mut map, from, (1, 1), &piece).unwrap();
    for (x, y) in [(0, 0), (1, 0), (1, 1), (2, 1)] {
        assert_eq!(name_at(&map, x, y).as_deref(), Some("Alton"));
    }
    assert_eq!(labels(&map), ["Alton"]);
}

#[test]
fn leaves_a_free_label_that_only_reads_the_same() {
    let mut map = new_map();
    station(&mut map, &[0], 0, "Alton");
    text(&mut map, 5.0, 5.0, "Alton");
    let from = area(0, 0, 0, 0);
    let piece = copy_area(&map, from, true);
    move_area(&mut map, from, (10, 10), &piece).unwrap();
    assert_eq!(labels(&map), ["Alton", "Alton"]);
}

#[test]
fn a_copy_keeps_all_but_the_names_and_their_labels() {
    let mut map = busy_map();
    let before = unordered(&map.to_serialized());
    let piece = copy_area(&map, everything(), false);
    place_piece(&mut map, &piece, (0, 20)).unwrap();

    let placed = copy_area(&map, area(0, 20, 9, 24), true).contents;
    let mut expected = copy_area(&busy_map(), everything(), true).contents;
    for track in &mut expected.tracks {
        track.text_index = None;
    }
    for element in expected
        .named_locations
        .iter_mut()
        .chain(&mut expected.concourses)
    {
        element.text_index = None;
    }
    expected.texts.retain(|t| t.readable_text == "note");
    assert_eq!(unordered(&placed), unordered(&expected));

    delete_area(&mut map, area(0, 20, 9, 24));
    assert_eq!(unordered(&map.to_serialized()), before);
}

#[test]
fn a_copy_can_be_placed_twice() {
    let mut map = busy_map();
    let piece = copy_area(&map, everything(), false);
    place_piece(&mut map, &piece, (0, 20)).unwrap();
    place_piece(&mut map, &piece, (0, 40)).unwrap();
    assert_eq!(map.total_track(), 30);
    let id = track_id(&map, 1, 21);
    map.set_platform1(id, false);
    assert!(track(&map, 1, 41).has_platform());
}

#[test]
fn platforms_placed_beside_a_station_take_its_name() {
    let mut map = new_map();
    station(&mut map, &[0, 1], 0, "Alton");
    platforms(&mut map, &[20, 21, 22], 0);
    let piece = copy_area(&map, area(20, 0, 22, 0), false);
    place_piece(&mut map, &piece, (2, 0)).unwrap();
    assert_eq!(xs(&map, [2, 3, 4], 0), all("Alton"));
    assert_eq!(name_at(&map, 20, 0), None);
}

#[test]
fn named_locations_take_the_name_of_the_one_beside_them() {
    for at in [2, -3] {
        let mut map = new_map();
        for x in [0, 1, 20, 21, 22] {
            straight(&mut map, x, 0);
            map.create_add_named_location(x, 0);
        }
        let label = text(&mut map, 0.0, 1.0, "Siding");
        for x in [0, 1] {
            let element = map.named_element_at(x, 0).unwrap();
            map.set_name(element, Some(label));
        }
        let piece = copy_area(&map, area(20, 0, 22, 0), false);
        place_piece(&mut map, &piece, (at, 0)).unwrap();
        assert_eq!(xs(&map, [at, at + 1, at + 2], 0), all("Siding"));
    }
}

#[test]
fn platforms_placed_between_two_stations_take_one_name() {
    let mut map = new_map();
    station(&mut map, &[0], 0, "Alton");
    station(&mut map, &[3], 0, "Barton");
    platforms(&mut map, &[10, 11], 0);
    let piece = copy_area(&map, area(10, 0, 11, 0), false);
    place_piece(&mut map, &piece, (1, 0)).unwrap();
    assert_eq!(xs(&map, [1, 2], 0), all("Alton"));
}

#[test]
fn does_not_name_plain_track_or_a_bridge_beside_a_station() {
    let mut map = new_map();
    station(&mut map, &[0], 0, "Alton");
    straight(&mut map, 20, 0);
    add(
        &mut map,
        Subtype::BridgeUnderpass(BridgeUnderpassType::Bridge1),
        20,
        1,
    );
    let piece = copy_area(&map, area(20, 0, 20, 1), false);
    place_piece(&mut map, &piece, (1, 0)).unwrap();
    place_piece(&mut map, &piece, (-1, -1)).unwrap();
    assert_eq!(name_at(&map, 1, 0), None);
    assert_eq!(name_at(&map, -1, 0), None);
}

#[test]
fn a_loaded_railway_is_not_named_from_its_neighbours() {
    let mut map = new_map();
    platforms(&mut map, &[1, 0], 0);
    let label = text(&mut map, 0.0, 2.0, "Alton");
    let element = map.named_element_at(0, 0).unwrap();
    map.set_name(element, Some(label));
    let loaded = RailMap::from_serialized(&map.to_serialized()).unwrap();
    assert_eq!(name_at(&loaded, 1, 0), None);
}

#[test]
fn portals_stay_paired_when_both_are_in_the_area() {
    for names in [true, false] {
        let mut map = portal_map();
        let piece = copy_area(&map, area(0, 0, 3, 0), names);
        place_piece(&mut map, &piece, (10, 5)).unwrap();
        for (a, b) in [((10, 5), (13, 5)), ((0, 0), (3, 0))] {
            let (a, b) = (track_id(&map, a.0, a.1), track_id(&map, b.0, b.1));
            assert_eq!(map.linked_partner(a), Some(b));
            assert_eq!(map.linked_partner(b), Some(a));
        }
    }
}

#[test]
fn a_portal_is_unpaired_when_its_partner_is_outside() {
    for names in [true, false] {
        let mut map = portal_map();
        let piece = copy_area(&map, area(0, 0, 1, 0), names);
        place_piece(&mut map, &piece, (10, 5)).unwrap();
        assert!(!map.is_linked(track_id(&map, 10, 5)));
        assert_eq!(
            map.linked_partner(track_id(&map, 3, 0)),
            map.track_id_at(0, 0)
        );
    }
}

fn blank(width: i32, height: i32) -> MapPiece {
    copy_area(&new_map(), area(0, 0, width - 1, height - 1), true)
}

#[test]
fn placing_clears_the_empty_cells_of_the_piece_and_nothing_around_it() {
    let mut map = busy_map();
    place_piece(&mut map, &blank(3, 1), (5, 0)).unwrap();
    assert!([5, 6, 7].iter().all(|&x| !map.has_track_at(x, 0)));
    assert!(map.has_track_at(4, 0) && map.has_track_at(8, 0));
}

#[test]
fn placing_over_part_of_a_station_leaves_the_name_on_the_rest() {
    let mut map = new_map();
    station(&mut map, &[0, 1, 2], 0, "Alton");
    station(&mut map, &[20], 0, "Barton");
    let from = area(20, 0, 20, 0);
    let piece = copy_area(&map, from, true);
    delete_area(&mut map, from);
    place_piece(&mut map, &piece, (1, 0)).unwrap();
    let names = [0, 1, 2].map(|x| name_at(&map, x, 0).unwrap());
    assert_eq!(names, ["Alton", "Barton", "Alton"]);
    assert_eq!(sorted_labels(&map), ["Alton", "Barton"]);
}

#[test]
fn placing_over_a_whole_station_takes_its_label() {
    let mut map = new_map();
    station_at(&mut map, &[0, 1], 0, "Alton", (9.0, 9.0));
    place_piece(&mut map, &blank(2, 1), (0, 0)).unwrap();
    assert!(labels(&map).is_empty());
}

#[test]
fn placing_over_a_portal_unpairs_the_other() {
    let mut map = portal_map();
    place_piece(&mut map, &blank(1, 1), (0, 0)).unwrap();
    assert!(!map.is_linked(track_id(&map, 3, 0)));
}

#[test]
fn placing_takes_a_label_that_starts_under_the_piece() {
    let mut map = new_map();
    text(&mut map, 0.0, 0.0, "starts under");
    text(&mut map, -1.0, 1.0, "runs into");
    place_piece(&mut map, &blank(3, 3), (0, 0)).unwrap();
    assert_eq!(labels(&map), ["runs into"]);
}

#[test]
fn a_cut_and_its_placing_are_undone_and_done_again() {
    let mut map = busy_map();
    station(&mut map, &[20, 21], 5, "Barton");
    let before = map.to_serialized();
    let from = area(3, 0, 8, 3);
    let piece = copy_area(&map, from, true);
    let (result, record) = map.recording(|map| move_area(map, from, (20, 5), &piece));
    result.unwrap();
    let after = map.to_serialized();
    assert_ne!(after, before);
    let again = map.put_back(record);
    assert_eq!(map.to_serialized(), before);
    map.put_back(again);
    assert_eq!(map.to_serialized(), after);
}

#[test]
fn counts_each_piece_and_a_label_that_is_not_a_stations() {
    let map = busy_map();
    // why: ten pieces of track, a named location, a concourse, a parapet and the note.
    assert_eq!(count_pieces(&map, everything(), None), 14);
    assert_eq!(count_pieces(&map, area(2, 2, 3, 3), None), 0);
    assert_eq!(count_pieces(&map, area(7, 1, 7, 1), None), 1);
    let four = area(1, 0, 4, 0);
    assert_eq!(count_pieces(&map, four, Some(area(0, 0, 2, 0))), 2);
    assert_eq!(count_pieces(&map, four, Some(four)), 0);
}
