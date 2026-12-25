use super::*;
use crate::enums::{BufferType, CurvedType, ExitType, LinkedType, StraightType, SwitchType};
use crate::track::Subtype;

const STRAIGHT: Subtype = Subtype::Straight(StraightType::StraightH);
const BUFFER: Subtype = Subtype::Buffer(BufferType::BufferRight);

fn faces(map: &RailMap, rear: i32, front: i32) -> bool {
    faces_buffers(map, at(rear), at(front))
}

/// why: points at 2, a siding above and buffers at the right-hand end.
fn siding(points: SwitchType) -> RailMap {
    let mut map = new_map();
    let switch = Subtype::Switch(points);
    for (gx, subtype) in (0..).zip([STRAIGHT, STRAIGHT, switch, STRAIGHT, BUFFER]) {
        place(&mut map, gx, 0, subtype, false);
    }
    map
}

#[test]
fn follows_the_track_the_train_faces_not_the_track_behind_it() {
    let map = line("X----]", &[]);
    assert!(faces(&map, 1, 2));
    assert!(!faces(&map, 2, 1));
}

#[test]
fn reports_a_train_already_standing_at_the_buffers() {
    assert!(faces(&line("X-PP]", &[]), 3, 4));
}

#[test]
fn goes_on_past_the_place_the_train_starts_at_but_stops_at_another() {
    let mut map = line("X-PPPP]", &[(5, "Beta")]);
    name_cells(&mut map, &[2, 3, 4], "Alpha", 0);
    assert!(!faces(&map, 2, 3));
    let mut alone = line("X-PPPP]", &[]);
    name_cells(&mut alone, &[2, 3, 4, 5], "Alpha", 0);
    assert!(faces(&alone, 2, 3));
}

/// A loop between two exits, its switches at 2 and 5.
fn passing_loop() -> RailMap {
    let mut map = new_map();
    let exit = |side| Subtype::Exit(side);
    let cells = [
        exit(ExitType::ExitLeft),
        STRAIGHT,
        Subtype::Switch(SwitchType::Switch1),
        STRAIGHT,
        STRAIGHT,
        Subtype::Switch(SwitchType::Switch2),
        STRAIGHT,
        exit(ExitType::ExitRight),
    ];
    for (gx, subtype) in (0..).zip(cells) {
        place(&mut map, gx, 0, subtype, false);
    }
    place(&mut map, 3, 1, Subtype::Curved(CurvedType::Curve1), false);
    place(&mut map, 4, 1, Subtype::Curved(CurvedType::Curve2), false);
    map
}

#[test]
fn stops_at_points_that_could_lead_two_ways_and_passes_those_that_lead_one_way() {
    assert!(!faces(&siding(SwitchType::Switch1), 0, 1));
    assert!(faces(&siding(SwitchType::Switch2), 0, 1));
    assert!(!faces(&passing_loop(), 3, 4));
}

#[test]
fn crosses_linked_track() {
    let mut map = new_map();
    place(&mut map, 0, 0, STRAIGHT, false);
    place(&mut map, 1, 0, STRAIGHT, false);
    let out = place(
        &mut map,
        2,
        0,
        Subtype::Linked(LinkedType::LinkRight),
        false,
    );
    let back = place(&mut map, 0, 3, Subtype::Linked(LinkedType::LinkLeft), false);
    place(&mut map, 1, 3, BUFFER, false);
    assert!(!faces(&map, 0, 1));
    assert!(map.connect_linked_tracks(out, back));
    assert!(faces(&map, 0, 1));
}

#[test]
fn gives_up_on_a_circle() {
    let mut map = new_map();
    for (gx, gy, curve) in [
        (0, 1, CurvedType::TightCurve1),
        (1, 1, CurvedType::TightCurve2),
        (0, 0, CurvedType::TightCurve3),
        (1, 0, CurvedType::TightCurve4),
    ] {
        place(&mut map, gx, gy, Subtype::Curved(curve), false);
    }
    assert!(!faces(&map, 0, 1));
}
