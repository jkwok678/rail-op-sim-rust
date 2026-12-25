use super::*;
use crate::enums::{
    BridgeUnderpassType, BufferType, CurvedType, DirectedType, Platform, SwitchType,
};

fn single(subtype: Subtype) -> (RailMap, TrackId) {
    let mut map = RailMap::new();
    let id = add(&mut map, subtype, 0, 0);
    (map, id)
}

fn platforms(map: &RailMap, id: TrackId) -> (bool, bool) {
    let track = map.track(id).unwrap();
    (track.platform1(), track.platform2())
}

#[test]
fn a_platform_needs_track_with_that_side_still_free() {
    let (mut map, _) = single(Subtype::Straight(StraightType::StraightH));
    assert!(!map.can_add_platform(Platform::Up, 1, 0));
    assert!(!map.can_add_platform(Platform::Left, 0, 0));
    assert!(map.can_add_platform(Platform::Up, 0, 0));
    map.add_platform(Platform::Up, 0, 0);
    assert!(!map.can_add_platform(Platform::Up, 0, 0));
    assert!(map.can_add_platform(Platform::Down, 0, 0));
}

#[test]
fn no_platform_beside_a_crossing_or_a_named_location() {
    let (mut crossing, _) = single(Subtype::Straight(StraightType::StraightH));
    crossing.add_level_crossing(0, 0);
    assert!(!crossing.can_add_platform(Platform::Up, 0, 0));

    let (mut named, _) = single(Subtype::Straight(StraightType::StraightH));
    named.create_add_named_location(0, 0);
    assert!(!named.can_add_platform(Platform::Up, 0, 0));
}

#[test]
fn each_side_of_each_piece_sets_its_platform() {
    use Platform::{Down, Left, Right, Up};
    let first = (true, false);
    let second = (false, true);
    let cases = [
        (Subtype::Straight(StraightType::StraightH), Up, first),
        (Subtype::Straight(StraightType::StraightH), Down, second),
        (Subtype::Straight(StraightType::StraightV), Left, first),
        (Subtype::Straight(StraightType::StraightV), Right, second),
        (Subtype::Directed(DirectedType::DirectedLeft), Up, first),
        (Subtype::Directed(DirectedType::DirectedLeft), Down, second),
        (Subtype::Directed(DirectedType::DirectedUp), Left, first),
        (Subtype::Buffer(BufferType::BufferLeft), Up, first),
        (Subtype::Buffer(BufferType::BufferUp), Left, first),
        (Subtype::Switch(SwitchType::SwitchTight1), Down, second),
        (Subtype::Switch(SwitchType::SwitchTight3), Up, first),
        (
            Subtype::Straight(StraightType::StraightLeftUp),
            Up,
            (false, false),
        ),
    ];
    for (subtype, side, expected) in cases {
        let (mut map, id) = single(subtype);
        map.add_platform(side, 0, 0);
        assert_eq!(platforms(&map, id), expected, "{subtype:?} {side:?}");
    }
}

#[test]
fn no_platform_on_a_crossing() {
    let (mut map, id) = single(Subtype::Straight(StraightType::StraightH));
    map.set_level_crossing(id, true);
    map.add_platform(Platform::Up, 0, 0);
    assert_eq!(platforms(&map, id), (false, false));
}

#[test]
fn edits_at_an_empty_cell_do_nothing() {
    let mut map = RailMap::new();
    assert_eq!(map.add_platform(Platform::Up, 999, 999), Naming::Unchanged);
    map.add_level_crossing(999, 999);
    assert!(!map.remove_platform(999, 999));
    assert!(!map.remove_level_crossing(999, 999));
}

#[test]
fn a_crossing_goes_on_plain_straight_track_only() {
    let (mut map, id) = single(Subtype::Straight(StraightType::StraightH));
    map.add_level_crossing(0, 0);
    assert!(map.track(id).unwrap().has_level_crossing());
    map.add_level_crossing(0, 0);
    assert!(map.track(id).unwrap().has_level_crossing());

    let (mut with_platform, id) = single(Subtype::Straight(StraightType::StraightH));
    with_platform.set_platform1(id, true);
    with_platform.add_level_crossing(0, 0);
    assert!(!with_platform.track(id).unwrap().has_level_crossing());

    let (mut curve, id) = single(Subtype::Curved(CurvedType::Curve1));
    curve.add_level_crossing(0, 0);
    assert!(!curve.track(id).unwrap().has_level_crossing());
}

#[test]
fn removing_platforms_clears_both() {
    let (mut map, id) = single(Subtype::Straight(StraightType::StraightH));
    assert!(!map.remove_platform(0, 0));
    map.set_platform1(id, true);
    map.set_platform2(id, true);
    assert!(map.remove_platform(0, 0));
    assert_eq!(platforms(&map, id), (false, false));
}

#[test]
fn a_shared_label_outlives_one_platform() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for x in [0, 1] {
        let id = straight_h(&mut map, x, 0);
        map.set_platform1(id, true);
    }
    map.create_add_link_text(0, 0, "Platform A", true, font());
    assert!(reading(&map, 0, 0).is_some() && reading(&map, 1, 0).is_some());
    assert!(map.remove_platform(0, 0));
    assert_eq!(reading(&map, 0, 0), None);
    assert_eq!(texts(&map), 1);
    assert!(reading(&map, 1, 0).is_some());
}

#[test]
fn a_label_goes_with_the_last_platform_it_named() {
    let (mut map, id) = single(Subtype::Straight(StraightType::StraightH));
    map.set_image_size(1.0);
    map.set_platform1(id, true);
    map.create_add_link_text(0, 0, "Platform A", true, font());
    assert!(map.remove_platform(0, 0));
    assert_eq!(texts(&map), 0);
}

#[test]
fn a_bridge_keeps_its_name_without_platforms() {
    let (mut map, _) = single(Subtype::BridgeUnderpass(BridgeUnderpassType::Bridge2));
    map.add_platform(Platform::Left, 0, 0);
    map.create_add_link_text(0, 0, "Bridge", true, font());
    assert!(reading(&map, 0, 0).is_some());
    assert!(map.remove_platform(0, 0));
    assert!(reading(&map, 0, 0).is_some());
}

#[test]
fn removing_a_crossing() {
    let (mut map, id) = single(Subtype::Straight(StraightType::StraightH));
    assert!(!map.remove_level_crossing(0, 0));
    map.set_level_crossing(id, true);
    assert!(map.remove_level_crossing(0, 0));
    assert!(!map.track(id).unwrap().has_level_crossing());
}
