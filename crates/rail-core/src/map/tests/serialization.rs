use super::*;
use crate::enums::{ExitType, ParapetType, SignalType, SwitchType};
use crate::track::{SignalAspect, TrackDataOptions};

fn loaded(data: &SerializedMap) -> RailMap {
    RailMap::from_serialized(data).unwrap()
}

/// One of every element, with the fields a save has to keep.
fn sample() -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    let platform = straight_h(&mut map, 0, 0);
    map.set_platform1(platform, true);
    let crossing = straight_h(&mut map, 1, 0);
    map.set_level_crossing(crossing, true);
    add(&mut map, Subtype::Straight(StraightType::StraightV), 2, 0);
    let options = TrackDataOptions {
        aspect: SignalAspect::ThreeAspect.value(),
        ..TrackDataOptions::default()
    };
    let signal = TrackData::with_options(Subtype::Signal(SignalType::SignalLeft), options);
    let signal = map.add_track(signal, 3, 0).unwrap();
    map.set_main_speed(signal, 90.0);
    map.set_main_length(signal, 45.0);
    let points = add(&mut map, Subtype::Switch(SwitchType::SwitchTight1), 4, 0);
    map.set_main_speed(points, 120.0);
    map.set_main_length(points, 60.0);
    map.set_secondary_speed(points, 70.0);
    map.set_secondary_length(points, 35.0);
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 1);
    let b = linked(&mut map, LinkedType::LinkRight, 1, 1);
    map.connect_linked_tracks(a, b);

    map.create_add_named_location(5, 0);
    let depot = map.create_add_text(5.0, 0.0, "Depot", font());
    map.set_name(map.named_element_at(5, 0).unwrap(), Some(depot));
    map.create_add_concourse(0, 2);
    let hall = map.create_add_text(0.0, 2.0, "Main Hall", font());
    map.set_name(map.named_element_at(0, 2).unwrap(), Some(hall));
    map.add_parapet(ParapetType::Parapet1, 1, 2);
    map.create_add_text(100.0, 100.0, "Sidings", font());
    map
}

#[test]
fn reproduces_the_same_map_through_the_file() {
    let original = sample();
    let text = original.to_yaml().unwrap();
    let restored = RailMap::from_yaml(&text).unwrap();
    assert_eq!(restored.to_serialized(), original.to_serialized());
    assert_eq!(restored.to_yaml().unwrap(), text);

    assert_eq!(restored.total_track(), original.total_track());
    assert_eq!(restored.image_size(), original.image_size());
    for (_, t) in original.tracks() {
        assert_eq!(restored.track_at(t.x, t.y), Some(t));
    }
    let a = restored.track_id_at(0, 1).unwrap();
    let b = restored.track_id_at(1, 1).unwrap();
    assert_eq!(restored.linked_partner(a), Some(b));
    assert_eq!(restored.linked_partner(b), Some(a));
    assert_eq!(reading(&restored, 5, 0).as_deref(), Some("Depot"));
    assert_eq!(reading(&restored, 0, 2).as_deref(), Some("Main Hall"));
    assert_eq!(
        restored.parapet_at(1, 2).unwrap().parapet_type,
        ParapetType::Parapet1
    );
    assert!(restored.texts().any(|(_, t)| t.location_x() == 100.0
        && t.readable_text() == "Sidings"
        && t.font() == &font()));
}

#[test]
fn clearing_empties_the_map() {
    let mut map = sample();
    map.clear_all();
    assert_eq!(map.total_track(), 0);
    assert_eq!(map.named_locations().count(), 0);
    assert_eq!(map.concourses().count(), 0);
    assert_eq!(map.parapets().count(), 0);
    assert_eq!(texts(&map), 0);
}

#[test]
fn a_location_stays_on_its_track_through_a_round_trip() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    map.create_add_named_location(0, 0);
    let restored = loaded(&map.to_serialized());
    let track = restored.track_id_at(0, 0).unwrap();
    assert!(restored.named_location_at(0, 0).is_some());
    assert_eq!(
        restored.riding_location(track),
        restored.named_location_at(0, 0)
    );
}

fn directions(map: &RailMap) -> usize {
    map.track_at(0, 0).unwrap().preferred_directions().len()
}

#[test]
fn keeps_preferred_directions_on_a_complete_railway() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add(&mut map, Subtype::Exit(ExitType::ExitLeft), -1, 0);
    let track = straight_h(&mut map, 0, 0);
    add(&mut map, Subtype::Exit(ExitType::ExitRight), 1, 0);
    map.add_preferred_direction(track, 3, 5);
    map.add_preferred_direction(track, 5, 3);
    let restored = loaded(&map.to_serialized());
    assert_eq!(
        restored.track_at(0, 0).unwrap().preferred_directions(),
        map.track(track).unwrap().preferred_directions()
    );
}

#[test]
fn drops_pairs_into_empty_space_on_load() {
    let mut map = RailMap::new();
    let track = straight_h(&mut map, 0, 0);
    map.add_preferred_direction(track, 3, 5);
    map.add_preferred_direction(track, 5, 3);
    assert_eq!(directions(&loaded(&map.to_serialized())), 0);
}

#[test]
fn leaves_out_directions_a_track_does_not_have() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    let saved = map.to_serialized();
    assert_eq!(saved.tracks[0].preferred_directions, None);
    assert!(!map.to_yaml().unwrap().contains("preferredDirections"));
    assert_eq!(directions(&loaded(&saved)), 0);
}

#[test]
fn skips_links_that_no_number_can_be() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    let text = map.to_yaml().unwrap().replace(
        "    secondaryLength: -1\n",
        "    secondaryLength: -1\n    preferredDirections:\n      - entry: -3\n        exit: 5\n      - entry: 300\n        exit: 9007199254740991\n",
    );
    assert_eq!(directions(&RailMap::from_yaml(&text).unwrap()), 0);
}

#[test]
fn leaves_an_end_unlinked_when_its_partner_does_not_link_back() {
    let mut source = RailMap::new();
    linked(&mut source, LinkedType::LinkLeft, 0, 0);
    linked(&mut source, LinkedType::LinkRight, 5, 0);
    let mut data = source.to_serialized();
    let are_linked = |data: &SerializedMap| {
        let map = loaded(data);
        map.tracks()
            .map(|(id, _)| map.is_linked(id))
            .collect::<Vec<_>>()
    };
    data.tracks[0].linked_to = Some([5.0, 0.0]);
    assert_eq!(are_linked(&data), [false, false]);
    data.tracks[1].linked_to = Some([0.0, 0.0]);
    assert_eq!(are_linked(&data), [true, true]);
}

#[test]
fn refuses_two_pieces_on_one_cell() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    let mut data = map.to_serialized();
    let mut other = data.tracks[0].clone();
    other.data = TrackData::new(Subtype::Straight(StraightType::StraightV));
    data.tracks.push(other);
    assert_eq!(
        RailMap::from_serialized(&data).unwrap_err().to_string(),
        "An element already exists at (0, 0)."
    );
}

const HOME: HomeView = HomeView {
    left: -3.25,
    bottom: -2.0,
    right: 8.0,
    top: 4.5,
};

#[test]
fn a_home_view_is_saved_with_the_railway() {
    let mut map = RailMap::new();
    assert!(!map.to_yaml().unwrap().contains("home"));
    map.set_home(Some(HOME));
    assert_eq!(loaded(&map.to_serialized()).home(), Some(HOME));
    map.clear_all();
    assert_eq!(map.home(), None);
}

fn saved() -> String {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    map.to_yaml().unwrap()
}

fn refusal(text: &str) -> String {
    SerializedMap::parse(text).unwrap_err().to_string()
}

#[test]
fn reads_a_saved_map_unchanged() {
    let map = sample();
    assert_eq!(
        SerializedMap::parse(&map.to_yaml().unwrap()).unwrap(),
        map.to_serialized()
    );
}

#[test]
fn refuses_what_is_not_a_map_of_fields() {
    for text in ["null", "railway", "[]", ""] {
        assert_eq!(
            refusal(text),
            "File is not a valid map (not an object).",
            "{text:?}"
        );
    }
}

#[test]
fn refuses_another_version_or_none() {
    for (text, found) in [
        ("version: 999", "999"),
        ("{}", "undefined"),
        ("version: '1'", "1"),
    ] {
        assert_eq!(
            refusal(text),
            format!("Unsupported map version: {found} (expected 1).")
        );
    }
}

#[test]
fn says_a_broken_file_is_not_yaml_in_one_line() {
    let said = refusal("version: [1\n  x: :");
    assert!(said.starts_with("File is not valid YAML. "), "{said}");
    assert!(!said.contains('\n'), "{said}");
}

#[test]
fn names_the_one_field_that_is_wrong() {
    let said = refusal(&saved().replace("imageSize: 16", "imageSize: '16'"));
    assert!(
        said.starts_with("File is not a valid map. imageSize: "),
        "{said}"
    );
    assert!(!said.contains("more"), "{said}");
}

#[test]
fn takes_whole_cells_however_they_are_written() {
    let text = saved()
        .replace("\n    x: 0\n", "\n    x: 34.0\n")
        .replace("\n    y: 0\n", "\n    y: -0.0\n");
    let map = RailMap::from_yaml(&text).unwrap();
    assert!(map.track_at(34, 0).is_some(), "{text}");
}

#[test]
fn refuses_a_cell_that_is_not_whole() {
    for cell in ["1.5", "3000000000", "1e300"] {
        let text = saved().replace("\n    x: 0\n", &format!("\n    x: {cell}\n"));
        let said = refusal(&text);
        assert!(
            said.starts_with("File is not a valid map. tracks.0.x: A cell must be a whole number"),
            "{said}"
        );
    }
}

#[test]
fn names_what_is_wrong_in_a_track_s_data() {
    for (from, to, expected) in [
        (
            "subtype: STRAIGHTH",
            "subtype: CURVE1",
            "tracks.0.data.subtype: Invalid subtype \"CURVE1\" for track kind \"straight\".",
        ),
        (
            "kind: straight",
            "kind: monorail",
            "tracks.0.data.kind: Unknown track kind: monorail",
        ),
        (
            "platform1: false",
            "platform1: maybe",
            "tracks.0.data.platform1: Expected true or false.",
        ),
        (
            "      platform2: false\n",
            "",
            "tracks.0.data: missing field `platform2`",
        ),
    ] {
        let said = refusal(&saved().replace(from, to));
        assert!(said.contains(expected), "{said}");
    }
}

#[test]
fn refuses_a_home_view_without_an_area_or_an_edge() {
    for home in [
        "{left: 0, bottom: 0, right: 1}",
        "{left: -3.25, bottom: -2, right: 8, top: '4'}",
        "{left: -3.25, bottom: -2, right: -3.25, top: 4.5}",
        "{left: -3.25, bottom: -2, right: 8, top: -3}",
        "null",
    ] {
        let said = refusal(&format!("{}home: {home}\n", saved()));
        assert!(said.starts_with("File is not a valid map. home"), "{said}");
    }
    let endless = format!(
        "{}home: {{left: 0, bottom: 0, right: .inf, top: 1}}\n",
        saved()
    );
    assert!(refusal(&endless).contains("non-finite"));
    let good = "home: {left: -3.25, bottom: -2, right: 8, top: 4.5}\n";
    let read = SerializedMap::parse(&(saved() + good)).unwrap();
    assert_eq!(read.home, Some(HOME));
}

#[test]
fn lists_the_first_problems_and_counts_the_rest() {
    let text = saved().replace(
        "tracks:\n",
        &format!("tracks:\n{}", "  - null\n".repeat(20)),
    );
    let said = refusal(&text);
    assert!(said.contains("tracks.0: "), "{said}");
    assert!(said.contains("tracks.2: "), "{said}");
    assert!(said.ends_with("; …and 17 more"), "{said}");
}

#[test]
fn lists_problems_of_different_parts_together() {
    let text = saved().replace("imageSize: 16", "imageSize: big")
        + "home: {left: 0, bottom: 0, right: 0, top: 1}\n";
    let said = refusal(&text);
    assert!(said.contains("imageSize: "), "{said}");
    assert!(said.contains("home: The home view has no area."), "{said}");
}
