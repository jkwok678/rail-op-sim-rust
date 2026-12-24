use rail_core::{
    enums::{BridgeUnderpassType, StraightType},
    map::RailMap,
    track::{Subtype, TrackDataOptions, TrackKind},
};

use super::*;
use crate::{art::ArtLibrary, camera::CellRange};

fn names<'a>(art: &'a ArtLibrary, scene: &MapScene, at: (i32, i32)) -> Vec<&'a str> {
    scene
        .cells
        .iter()
        .filter(|cell| (cell.x, cell.y) == at)
        .map(|cell| art.name(cell.art).unwrap())
        .collect()
}

#[test]
fn a_cell_stacks_as_the_web_app_stacks_it() {
    let art = ArtLibrary::load().unwrap();
    let pieces = PieceArt::new(&art).unwrap();
    let straight = TrackData::with_options(
        Subtype::Straight(StraightType::StraightH),
        TrackDataOptions {
            platform1: true,
            platform2: true,
            level_crossing: true,
            ..Default::default()
        },
    );
    let bridge = TrackData::new(Subtype::BridgeUnderpass(BridgeUnderpassType::Bridge1));
    let named = PieceFlags {
        named: true,
        linked: false,
    };
    let scene = build(
        &pieces,
        [
            Piece {
                x: 0,
                y: 0,
                data: &straight,
                flags: named,
            },
            Piece {
                x: 1,
                y: 0,
                data: &bridge,
                flags: PieceFlags::default(),
            },
        ],
        [
            Place {
                x: 0,
                y: 0,
                named: true,
            },
            Place {
                x: 2,
                y: 0,
                named: false,
            },
        ],
        [Place {
            x: 3,
            y: 0,
            named: true,
        }],
        [Parapet {
            x: 4,
            y: -2,
            parapet: ParapetType::Parapet28,
        }],
        [],
    );
    assert_eq!(
        names(&art, &scene, (0, 0)),
        [
            "namedLocationSet.svg",
            "straightH.svg",
            "platformUpSet.svg",
            "platformDownSet.svg",
            "levelCrossingH.svg",
        ]
    );
    assert_eq!(
        names(&art, &scene, (1, 0)),
        ["bridgeUnset1.svg", "bridgeUnset1.svg"]
    );
    assert_eq!(names(&art, &scene, (2, 0)), ["namedLocationUnset.svg"]);
    assert_eq!(names(&art, &scene, (3, 0)), ["concourseSet.svg"]);
    assert_eq!(names(&art, &scene, (4, -2)), ["parapet28.svg"]);
    // why: every base is under every fitting, as the web app's layers are.
    let order: Vec<_> = scene.cells.iter().map(|cell| (cell.x, cell.y)).collect();
    assert_eq!(order[..3], [(0, 0), (0, 0), (1, 0)]);
}

#[test]
fn labels_keep_their_style_and_widen_the_bounds() {
    let art = ArtLibrary::load().unwrap();
    let text = |color| Text {
        x: -2.5,
        y: 3.25,
        text: "Home",
        family: "MS Sans Serif",
        point_size: 12.0,
        bold: true,
        italic: true,
        underline: true,
        strikethrough: true,
        color,
    };
    let scene = build(
        &PieceArt::new(&art).unwrap(),
        [],
        [],
        [],
        [],
        [
            text(Some("#008000")),
            text(Some("#F80")),
            text(None),
            text(Some("red")),
        ],
    );
    let colors: Vec<_> = scene.labels.iter().map(|label| label.color).collect();
    assert_eq!(
        colors,
        [Some(Rgb(0, 128, 0)), Some(Rgb(255, 136, 0)), None, None]
    );
    let first = scene.labels.first().unwrap();
    assert!(first.bold && first.italic && first.underline && first.strikethrough);
    assert_eq!((first.x, first.y, first.point_size), (-2.5, 3.25, 12.0));
    assert_eq!(
        scene.bounds(),
        Some(CellRange {
            min_x: -3,
            max_x: -2,
            min_y: 3,
            max_y: 4,
        })
    );
}

#[test]
fn a_loaded_railway_shows_its_links_as_paired_and_its_platforms_as_named() {
    let art = ArtLibrary::load().unwrap();
    let map = RailMap::from_yaml(include_str!(
        "../../../../test-data/Lea Valley.railway.yaml"
    ))
    .unwrap();
    let scene = from_map(&PieceArt::new(&art).unwrap(), &map);
    let shown = |prefix: &str, suffix: &str| {
        scene
            .cells
            .iter()
            .filter_map(|cell| art.name(cell.art))
            .filter(|name| name.starts_with(prefix) && name.ends_with(suffix))
            .count()
    };
    let linked = map.tracks_of_kind(TrackKind::Linked).count();
    assert!(linked > 0);
    assert_eq!(shown("link", "Set.svg"), linked);
    assert_eq!(shown("link", "Unset.svg"), 0);
    assert!(shown("platform", "Set.svg") > 0);
}
