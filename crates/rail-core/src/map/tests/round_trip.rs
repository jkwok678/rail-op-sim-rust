use proptest::prelude::*;

use super::*;
use crate::elements::Font;
use crate::enums::ParapetType;
use crate::map::SerializedDirection;
use crate::track::{TrackDataOptions, TrackKind};

type Cell = (i32, i32);

fn cell() -> impl Strategy<Value = Cell> {
    (0..8, 0..5)
}

fn finite() -> impl Strategy<Value = f64> {
    any::<f64>().prop_filter("finite, and not -0", |n| {
        n.is_finite() && !(*n == 0.0 && n.is_sign_negative())
    })
}

fn track_data() -> impl Strategy<Value = TrackData> {
    (
        prop::sample::select(TrackKind::ALL),
        any::<prop::sample::Index>(),
        any::<(bool, bool, bool)>(),
        0..5,
    )
        .prop_map(
            |(kind, subtype, (platform1, platform2, level_crossing), aspect)| {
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

fn any_font() -> impl Strategy<Value = Font> {
    (
        "\\PC{0,8}",
        6..48,
        any::<[Option<bool>; 4]>(),
        prop::option::of("#[0-9a-f]{6}"),
    )
        .prop_map(
            |(family, size, [bold, italic, underline, strikethrough], color)| Font {
                family,
                point_size: f64::from(size),
                bold,
                italic,
                underline,
                strikethrough,
                color,
            },
        )
}

fn any_text() -> impl Strategy<Value = SerializedText> {
    (finite(), finite(), any::<String>(), any_font()).prop_map(|(x, y, readable_text, font)| {
        SerializedText {
            x,
            y,
            readable_text,
            font,
        }
    })
}

type Label = Option<usize>;

fn label() -> impl Strategy<Value = Label> {
    prop::option::of(0..6_usize)
}

/// why: a candidate file, so loading it gives a railway the editor could have
/// drawn: cells are distinct and linked tracks are paired in order.
fn candidate() -> impl Strategy<Value = SerializedMap> {
    let track = (
        track_data(),
        1..400,
        prop::collection::vec((0..10_i64, 0..10_i64), 0..3),
        label(),
    );
    (
        prop::sample::select(vec![1, 16]),
        prop::collection::btree_map(cell(), track, 0..16),
        prop::collection::vec(any_text(), 0..4),
        prop::collection::vec((cell(), label()), 0..4),
        prop::collection::vec((cell(), label()), 0..3),
        prop::collection::vec((cell(), prop::sample::select(ParapetType::ALL)), 0..3),
    )
        .prop_map(|(size, tracks, texts, locations, concourses, parapets)| {
            let linked: Vec<Cell> = tracks
                .iter()
                .filter(|(_, t)| t.0.kind() == TrackKind::Linked)
                .map(|(&at, _)| at)
                .collect();
            let partner = |at: Cell| {
                let i = linked.iter().position(|&c| c == at)?;
                let &(x, y) = linked.get(i ^ 1)?;
                Some([f64::from(x * size), f64::from(y * size)])
            };
            let named = |elements: Vec<(Cell, Label)>| {
                elements
                    .into_iter()
                    .map(|((x, y), text_index)| SerializedNamedElement {
                        x: x * size,
                        y: y * size,
                        text_index,
                    })
                    .collect()
            };
            SerializedMap {
                version: SERIALIZED_MAP_VERSION,
                image_size: f64::from(size),
                tracks: tracks
                    .into_iter()
                    .map(|(at, (data, speed, pairs, text_index))| SerializedTrack {
                        data,
                        x: at.0 * size,
                        y: at.1 * size,
                        main_speed: f64::from(speed),
                        main_length: f64::from(speed * 2),
                        secondary_speed: f64::from(speed * 3),
                        secondary_length: f64::from(speed * 4),
                        linked_to: partner(at),
                        preferred_directions: (!pairs.is_empty()).then(|| {
                            pairs
                                .into_iter()
                                .map(|(entry, exit)| SerializedDirection { entry, exit })
                                .collect()
                        }),
                        text_index,
                    })
                    .collect(),
                named_locations: named(locations),
                concourses: named(concourses),
                parapets: parapets
                    .into_iter()
                    .map(|((x, y), parapet_type)| SerializedParapet {
                        parapet_type,
                        x: x * size,
                        y: y * size,
                    })
                    .collect(),
                texts,
                home: None,
                pictures: None,
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    /// why: one load drops what a railway cannot hold; after that nothing changes.
    #[test]
    fn settles_any_loaded_railway_after_one_load(data in candidate()) {
        let saved = RailMap::from_serialized(&data).unwrap().to_serialized();
        let reloaded = RailMap::from_serialized(&saved).unwrap();
        prop_assert_eq!(reloaded.to_serialized(), saved);
    }

    #[test]
    fn passes_its_own_file_through_the_checks_unchanged(data in candidate()) {
        let map = RailMap::from_serialized(&data).unwrap();
        let text = map.to_yaml().unwrap();
        prop_assert_eq!(SerializedMap::parse(&text).unwrap(), map.to_serialized());
        prop_assert_eq!(RailMap::from_yaml(&text).unwrap().to_yaml().unwrap(), text);
    }
}
