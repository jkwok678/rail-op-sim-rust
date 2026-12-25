use proptest::prelude::*;
use rail_core::elements::Font;
use rail_core::map::{
    RailMap, SERIALIZED_MAP_VERSION, SerializedDirection, SerializedMap, SerializedNamedElement,
    SerializedText, SerializedTrack,
};
use rail_core::track::{Subtype, TrackData, TrackDataOptions, TrackKind};

use crate::fixtures::CELL;
use crate::graph::build_graph;

fn track_data() -> impl Strategy<Value = TrackData> {
    let kind = prop::sample::select(TrackKind::ALL);
    let subtype = any::<prop::sample::Index>();
    (kind, subtype, any::<[bool; 3]>(), 0..5).prop_map(
        |(kind, subtype, [platform1, platform2, level_crossing], aspect)| {
            let options = TrackDataOptions {
                platform1,
                platform2,
                level_crossing,
                aspect,
            };
            TrackData::with_options(*subtype.get(&Subtype::of_kind(kind)), options)
        },
    )
}

/// A file with what the engine reads of a railway: track, names and directions.
/// Linked tracks are paired in order.
fn railway_file() -> impl Strategy<Value = SerializedMap> {
    let label = || prop::option::of(0..4_usize);
    let pairs = prop::collection::vec((0..10_i64, 0..10_i64), 0..4);
    let track = (track_data(), [1..400, 1..400], pairs, label());
    let at = || (0..8, 0..5).prop_map(|(gx, gy)| (gx * CELL, gy * CELL));
    (
        prop::collection::btree_map(at(), track, 0..16),
        prop::collection::btree_map(at(), label(), 0..4),
    )
        .prop_map(|(tracks, locations)| {
            let kinds = tracks.iter().map(|(&at, track)| (at, track.0.kind()));
            let linked = kinds.filter(|(_, kind)| *kind == TrackKind::Linked);
            let linked: Vec<(i32, i32)> = linked.map(|(at, _)| at).collect();
            let partner = |at| {
                let place = linked.iter().position(|&other| other == at)?;
                let &(x, y) = linked.get(place ^ 1)?;
                Some([f64::from(x), f64::from(y)])
            };
            let tracks = tracks.into_iter();
            SerializedMap {
                version: SERIALIZED_MAP_VERSION,
                image_size: f64::from(CELL),
                tracks: tracks
                    .map(|((x, y), (data, [speed, length], pairs, text_index))| {
                        let direction = |(entry, exit)| SerializedDirection { entry, exit };
                        SerializedTrack {
                            data,
                            x,
                            y,
                            main_speed: f64::from(speed),
                            main_length: f64::from(length),
                            secondary_speed: f64::from(speed * 2),
                            secondary_length: f64::from(length * 2),
                            linked_to: partner((x, y)),
                            preferred_directions: Some(pairs.into_iter().map(direction).collect()),
                            text_index,
                        }
                    })
                    .collect(),
                named_locations: locations
                    .into_iter()
                    .map(|((x, y), text_index)| SerializedNamedElement { x, y, text_index })
                    .collect(),
                concourses: Vec::new(),
                parapets: Vec::new(),
                texts: ["Ashfield", "Barton", "Cobham", "Dunmore"]
                    .map(|name| SerializedText {
                        x: 0.0,
                        y: 0.0,
                        readable_text: name.to_owned(),
                        font: Font::new("sans-serif", 12.0),
                    })
                    .into(),
                home: None,
                pictures: None,
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn the_engine_has_the_same_track_graph_after_a_save_and_a_load(file in railway_file()) {
        let map = RailMap::from_serialized(&file).unwrap();
        let reloaded = RailMap::from_serialized(&map.to_serialized()).unwrap();
        prop_assert_eq!(build_graph(&reloaded), build_graph(&map));
    }
}
