//! The track tables against what the web app gives, and against the real railway files.

// why: clippy only excuses unwrap in helpers that sit inside a test module.
#[cfg(test)]
mod tables {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use rail_core::enums::{ParapetType, Platform};
    use rail_core::track::{
        Subtype, Track, TrackData, TrackDataOptions, TrackKind, Turn, is_traversable_link_pair,
        turn_link, turn_parapet, turn_track,
    };
    use serde_json::{Value, json};

    fn pairs() -> impl Iterator<Item = (u8, u8)> {
        (0..9).flat_map(|a| (0..9).map(move |b| (a, b)))
    }

    fn bits(test: impl Fn(u8, u8) -> bool) -> String {
        pairs()
            .map(|(a, b)| if test(a, b) { '1' } else { '0' })
            .collect()
    }

    fn kind_entry(kind: TrackKind) -> Value {
        let meta = kind.meta();
        json!({
            "kind": kind.as_str(),
            "meta": {
                "hasSecondaryPath": meta.has_secondary_path,
                "supportsPlatforms": meta.supports_platforms,
                "supportsLevelCrossing": meta.supports_level_crossing,
                "canAddNamedLocationSubtypes": meta
                    .can_add_named_location_subtypes
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>(),
            },
            "label": kind.label(),
            "short": kind.short_label(),
            "phrase": kind.phrase(),
        })
    }

    fn platform_turns(subtype: Subtype) -> Vec<String> {
        let flags = [(false, false), (true, false), (false, true), (true, true)];
        Turn::ALL
            .iter()
            .map(|&turn| {
                flags
                    .map(|(platform1, platform2)| {
                        let options = TrackDataOptions {
                            platform1,
                            platform2,
                            ..TrackDataOptions::default()
                        };
                        let data = turn_track(TrackData::with_options(subtype, options), turn).data;
                        let (first, second) = data.platforms().unwrap_or_default();
                        format!("{}{}", u8::from(first), u8::from(second))
                    })
                    .join(" ")
            })
            .collect()
    }

    fn piece_entry(subtype: Subtype) -> Value {
        let data = TrackData::new(subtype);
        let track = Track::new(data, 0, 0);
        json!({
            "kind": subtype.kind().as_str(),
            "subtype": subtype.as_str(),
            "links": subtype.links(),
            "flow": subtype.directed_flow().map(|f| [f.entry, f.exit]),
            "any": bits(|a, b| is_traversable_link_pair(subtype, a, b, false)),
            "oneWay": bits(|a, b| is_traversable_link_pair(subtype, a, b, true)),
            "preferred": bits(|a, b| track.clone().add_preferred_direction(a, b)),
            "rails": subtype
                .rails()
                .iter()
                .map(|r| [r.a, r.b, u8::from(r.secondary)])
                .collect::<Vec<_>>(),
            "top": subtype.flyover_top_links(),
            "facing": subtype.signal_facing_exit(),
            "slots": subtype.platform_slots().map(|s| {
                [s.platform1.map(Platform::as_str), s.platform2.map(Platform::as_str)]
            }),
            "code": subtype.code(),
            "turns": Turn::ALL
                .iter()
                .map(|&turn| {
                    let turned = turn_track(data, turn);
                    json!([turned.data.subtype().as_str(), u8::from(turned.swaps_rails)])
                })
                .collect::<Vec<_>>(),
            "platforms": subtype
                .kind()
                .supports_platforms()
                .then(|| platform_turns(subtype)),
        })
    }

    fn assert_entries(name: &str, expected: &Value, actual: &[Value]) {
        let expected = expected.as_array().unwrap();
        assert_eq!(expected.len(), actual.len(), "{name}");
        for (expected, actual) in expected.iter().zip(actual) {
            assert_eq!(actual, expected, "{name}");
        }
    }

    #[test]
    fn agrees_with_the_web_app_on_every_entry() {
        let fixture: Value =
            serde_json::from_str(include_str!("fixtures/track-tables.json")).unwrap();

        let turns: Vec<_> = Turn::ALL.iter().map(|t| t.as_str()).collect();
        assert_eq!(json!(turns), fixture["turns"]);

        let turn_links: Vec<_> = Turn::ALL
            .iter()
            .map(|&turn| json!((0..9).map(|l| turn_link(l, turn)).collect::<Vec<_>>()))
            .collect();
        assert_entries("turnLinks", &fixture["turnLinks"], &turn_links);

        let parapets: Vec<_> = ParapetType::ALL
            .iter()
            .map(|&parapet| {
                let mut row = vec![parapet.as_str()];
                row.extend(
                    Turn::ALL
                        .iter()
                        .map(|&turn| turn_parapet(parapet, turn).as_str()),
                );
                json!(row)
            })
            .collect();
        assert_entries("parapets", &fixture["parapets"], &parapets);

        let kinds: Vec<_> = TrackKind::ALL.iter().copied().map(kind_entry).collect();
        assert_entries("kinds", &fixture["kinds"], &kinds);

        let pieces: Vec<_> = TrackKind::ALL
            .iter()
            .flat_map(|&kind| Subtype::of_kind(kind))
            .map(piece_entry)
            .collect();
        assert_entries("pieces", &fixture["pieces"], &pieces);
    }

    fn railway_files(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                railway_files(&path, found);
            } else if path.to_string_lossy().ends_with("railway.yaml") {
                found.push(path);
            }
        }
    }

    #[test]
    fn knows_every_piece_in_the_real_railways() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        railway_files(&root.join("scenarios"), &mut files);
        railway_files(&root.join("test-data"), &mut files);
        assert!(files.len() > 3, "{files:?}");

        let mut seen = BTreeSet::new();
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let mut kind = None;
            for line in text.lines() {
                let line = line.trim_start().trim_start_matches("- ");
                if let Some(value) = line.strip_prefix("kind: ") {
                    kind = Some(value.trim());
                } else if let Some(subtype) = line.strip_prefix("subtype: ") {
                    let kind = kind.take().unwrap();
                    let piece = Subtype::parse(kind, subtype.trim())
                        .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
                    seen.insert(piece.kind().as_str());
                }
            }
        }
        assert!(seen.len() > 5, "{seen:?}");
    }
}
