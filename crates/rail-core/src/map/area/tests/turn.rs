use super::*;
use crate::enums::CurvedType;
use crate::map::connectivity::connectivity_report;
use crate::track::SignalAspect;

/// The turns that together give the piece back.
const CYCLES: [&[Turn]; 7] = [
    &[Turn::Mirror, Turn::Mirror],
    &[Turn::Flip, Turn::Flip],
    &[Turn::Half, Turn::Half],
    &[Turn::Right, Turn::Right, Turn::Right, Turn::Right],
    &[Turn::Left, Turn::Left, Turn::Left, Turn::Left],
    &[Turn::Right, Turn::Left],
    &[Turn::Mirror, Turn::Flip, Turn::Half],
];

fn turn_all(piece: &MapPiece, turns: &[Turn]) -> MapPiece {
    turns
        .iter()
        .fold(piece.clone(), |piece, &turn| turn_piece(&piece, turn))
}

fn whole(contents: SerializedMap) -> MapPiece {
    MapPiece {
        width: 8,
        height: 5,
        contents,
    }
}

fn load(contents: &SerializedMap) -> RailMap {
    RailMap::from_serialized(contents).unwrap()
}

/// A railway of 8 by 5 cells with a bit of everything, as a file of it.
fn random_railway(seed: u64) -> SerializedMap {
    let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut map = new_map();
    map.deferring_revalidation(|map| {
        for _ in 0..random.below(30) {
            let (x, y) = (random.below(8), random.below(5));
            let subtype = random.subtype();
            if map.add_track(TrackData::new(subtype), x, y).is_ok() {
                let id = track_id(map, x, y);
                map.set_main_speed(id, f64::from(random.below(100) + 1));
                map.set_secondary_speed(id, f64::from(random.below(100) + 1));
                match random.below(6) {
                    0 => {
                        let side = random.pick(Platform::ALL);
                        map.add_platform(side, x, y);
                    }
                    1 => map.add_level_crossing(x, y),
                    2 => {
                        map.add_named_location(x, y);
                    }
                    _ => {}
                }
            }
        }
        for _ in 0..random.below(4) {
            let (x, y) = (random.below(8), random.below(5));
            match random.below(3) {
                0 => {
                    map.add_concourse(x, y);
                }
                1 => {
                    map.add_named_location(x, y);
                }
                _ => {
                    map.add_parapet(random.pick(ParapetType::ALL), x, y);
                }
            }
        }
        let linked: Vec<TrackId> = map
            .tracks_of_kind(crate::track::TrackKind::Linked)
            .map(|(id, _)| id)
            .collect();
        for pair in linked.as_chunks::<2>().0 {
            map.connect_linked_tracks(pair[0], pair[1]);
        }
    });
    allow_both_directions(&mut map, area(0, 0, random.below(8), 4));
    map.to_serialized()
}

#[test]
fn turns_the_bottom_left_corner_of_a_3_by_2_piece() {
    for (turn, at) in [
        (Turn::Mirror, (2, 0)),
        (Turn::Flip, (0, 1)),
        (Turn::Right, (0, 2)),
        (Turn::Left, (1, 0)),
        (Turn::Half, (2, 1)),
    ] {
        assert_eq!(turn_point((0, 0), (3, 2), turn), at, "{turn:?}");
    }
}

/// Mirrored, "/" becomes "\", so what was the main rail is the secondary one.
fn small_piece() -> MapPiece {
    let mut map = new_map();
    straight(&mut map, 0, 0);
    map.add_platform(Platform::Up, 0, 0);
    let label = text(&mut map, 0.0, 1.0, "Alton");
    map.link_local_text(0, 0, label);
    let signal = add(&mut map, Subtype::Signal(SignalType::SignalRight), 1, 0);
    map.set_aspect(signal, SignalAspect::Shunt);
    map.create_add_concourse(0, 1);
    map.add_parapet(ParapetType::Parapet1, 2, 1);
    map.create_add_named_location(3, 1);
    copy_area(&map, area(0, 0, 3, 1), true)
}

#[test]
fn turns_every_kind_of_piece_with_its_place() {
    let turned = turn_piece(&small_piece(), Turn::Right);
    assert_eq!((turned.width, turned.height), (2, 4));
    let contents = turned.contents;
    let [platform, signal] = &contents.tracks[..] else {
        panic!("two tracks");
    };
    assert_eq!((platform.x, platform.y), (0, 3));
    assert_eq!(
        platform.data.subtype(),
        Subtype::Straight(StraightType::StraightV)
    );
    assert_eq!(platform.data.platforms(), Some((false, true)));
    assert_eq!(platform.text_index, Some(0));
    assert_eq!((signal.x, signal.y), (0, 2));
    assert_eq!(
        signal.data.subtype(),
        Subtype::Signal(SignalType::SignalDown)
    );
    assert_eq!(signal.data.options().aspect, SignalAspect::Shunt.value());
    let at = |e: &crate::map::SerializedNamedElement| (e.x, e.y, e.text_index);
    assert_eq!(at(&contents.concourses[0]), (1, 3, Some(0)));
    assert_eq!(at(&contents.named_locations[0]), (1, 0, None));
    let parapet = contents.parapets[0];
    assert_eq!(
        (parapet.parapet_type, parapet.x, parapet.y),
        (ParapetType::Parapet11, 1, 1)
    );
}

#[test]
fn moves_a_label_about_its_middle() {
    let mut map = new_map();
    // why: four letters of 8 points are one cell wide, half the font height for each.
    map.create_add_text(1.0, 2.0, "note", Font::new("Arial", 8.0));
    let piece = copy_area(&map, area(0, 0, 5, 3), true);
    for (turn, at) in [
        (Turn::Mirror, (3.0, 2.0)),
        (Turn::Flip, (1.0, 1.0)),
        (Turn::Right, (1.5, 3.5)),
        (Turn::Left, (0.5, 1.5)),
        (Turn::Half, (3.0, 1.0)),
    ] {
        let turned = turn_piece(&piece, turn);
        let label = &turned.contents.texts[0];
        assert_eq!((label.x, label.y), at, "{turn:?}");
    }
}

#[test]
fn keeps_speeds_and_lengths_on_their_rails() {
    let mut map = new_map();
    let crossover = add(
        &mut map,
        Subtype::Crossover(CrossoverType::Crossover1),
        0,
        0,
    );
    map.set_main_speed(crossover, 80.0);
    map.set_main_length(crossover, 150.0);
    map.set_secondary_speed(crossover, 40.0);
    map.set_secondary_length(crossover, 60.0);
    let piece = copy_area(&map, area(0, 0, 0, 0), true);
    let figures = |turn| {
        let track = &turn_piece(&piece, turn).contents.tracks[0];
        [
            track.main_speed,
            track.main_length,
            track.secondary_speed,
            track.secondary_length,
        ]
    };
    // why: both rails of this one map to each other in a quarter turn, and each to itself in a half turn.
    assert_eq!(figures(Turn::Right), [40.0, 60.0, 80.0, 150.0]);
    assert_eq!(figures(Turn::Half), [80.0, 150.0, 40.0, 60.0]);
}

#[test]
fn gives_any_turned_railway_back() {
    for seed in 0..200 {
        // why: a file can hold a platform on the wrong side of points, which the first turn drops.
        let piece = turn_piece(&whole(random_railway(seed)), Turn::Mirror);
        let before = piece.clone();
        for turns in CYCLES {
            assert_eq!(turn_all(&piece, turns), piece, "seed {seed} {turns:?}");
        }
        assert_eq!(piece, before);
    }
}

fn joins(contents: &SerializedMap) -> [usize; 5] {
    let map = load(contents);
    let report = connectivity_report(&map);
    let directions = map.tracks().map(|(_, t)| t.preferred_directions().len());
    [
        directions.sum(),
        report.dangling.len(),
        report.unpaired_linked.len(),
        report.undirected.len(),
        report.broken_routes.len(),
    ]
}

#[test]
fn a_turned_railway_joins_the_same_track_and_keeps_all_directions() {
    for seed in 0..200 {
        let saved = random_railway(seed);
        for &turn in Turn::ALL {
            let turned = turn_piece(&whole(saved.clone()), turn).contents;
            assert_eq!(joins(&turned), joins(&saved), "seed {seed} {turn:?}");
        }
    }
}

#[test]
fn keeps_portals_paired_both_ways() {
    for &turn in Turn::ALL {
        let mut map = new_map();
        let a = add(&mut map, Subtype::Linked(LinkedType::LinkRight), 0, 0);
        let b = add(&mut map, Subtype::Linked(LinkedType::LinkLeft), 3, 1);
        map.connect_linked_tracks(a, b);
        let piece = copy_area(&map, area(0, 0, 3, 1), true);
        let turned = load(&turn_piece(&piece, turn).contents);
        let [first, second] = [(0, 0), (3, 1)].map(|point| {
            let (x, y) = turn_point(point, (piece.width, piece.height), turn);
            track_id(&turned, x, y)
        });
        assert_eq!(turned.linked_partner(first), Some(second));
        assert_eq!(turned.linked_partner(second), Some(first));
    }
}

#[test]
fn a_turn_in_place_keeps_directions_where_the_track_still_joins() {
    let mut map = new_map();
    add(&mut map, Subtype::Exit(ExitType::ExitLeft), 0, 0);
    for x in 1..8 {
        straight(&mut map, x, 0);
    }
    add(&mut map, Subtype::Exit(ExitType::ExitRight), 8, 0);
    direct(&mut map, (0, 0), (8, 0));
    let directions = |map: &RailMap| -> Vec<usize> {
        map.tracks()
            .map(|(_, t)| t.preferred_directions().len())
            .collect()
    };
    let before = directions(&map);
    assert_eq!(before, [1; 9]);

    let middle = area(3, -1, 5, 1);
    let turn_in_place = |map: &mut RailMap, turn| {
        let piece = turn_piece(&copy_area(map, middle, true), turn);
        move_area(map, middle, (3, -1), &piece).unwrap();
    };
    turn_in_place(&mut map, Turn::Flip);
    assert_eq!(directions(&map), before);
    // why: the track then runs up the area, so only the open edges lose theirs.
    turn_in_place(&mut map, Turn::Right);
    let mut after = directions(&map);
    after.sort();
    assert_eq!(after, [0, 0, 0, 0, 1, 1, 1, 1, 1]);
}

#[test]
fn keeps_a_loop_of_track_connected() {
    let mut map = new_map();
    for (curve, x, y) in [
        (CurvedType::TightCurve1, 0, 2),
        (CurvedType::TightCurve2, 2, 2),
        (CurvedType::TightCurve3, 0, 0),
        (CurvedType::TightCurve4, 2, 0),
    ] {
        add(&mut map, Subtype::Curved(curve), x, y);
    }
    for at in [0, 2] {
        straight(&mut map, 1, at);
        add(&mut map, Subtype::Straight(StraightType::StraightV), at, 1);
    }
    assert!(connectivity_report(&map).dangling.is_empty());
    for &turn in Turn::ALL {
        let turned = turn_piece(&whole(map.to_serialized()), turn);
        let report = connectivity_report(&load(&turned.contents));
        assert!(report.dangling.is_empty(), "{turn:?}");
        assert_eq!(report.total, map.total_track());
    }
}
