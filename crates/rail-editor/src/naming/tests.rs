use rail_core::{enums::Platform, map::RailMap, track::TrackKind};

use super::{NameableKind, name_at, nameable_kind_at, set_element_name};
use crate::editor::tests::{add, add_straight};

fn map() -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for gx in [0, 1] {
        add_straight(&mut map, gx, 0);
        map.add_platform(Platform::Up, gx, 0);
    }
    add(&mut map, TrackKind::BridgeUnderpass, "BRIDGE1", 5, 0);
    add_straight(&mut map, 7, 0);
    map.add_named_location(7, 0);
    map.add_concourse(9, 0);
    map
}

#[test]
fn says_what_can_be_named() {
    let map = map();
    let kind = |gx| nameable_kind_at(&map, gx, 0);
    assert_eq!(kind(0), Some(NameableKind::Platform));
    assert_eq!(kind(5), Some(NameableKind::BridgeUnderpass));
    assert_eq!(kind(7), Some(NameableKind::NamedLocation));
    assert_eq!(kind(9), Some(NameableKind::Concourse));
    assert_eq!(kind(20), None);
    assert_eq!(
        name_at(&map, 0, 0, NameableKind::Platform).as_deref(),
        Some("")
    );
    assert_eq!(name_at(&map, 0, 0, NameableKind::Concourse), None);
}

#[test]
fn names_renames_and_unnames_an_element() {
    let mut map = map();
    let name = |map: &RailMap, gx| name_at(map, gx, 0, NameableKind::Platform);
    set_element_name(&mut map, 0, 0, NameableKind::Platform, "");
    assert_eq!(map.texts().count(), 0);
    set_element_name(&mut map, 0, 0, NameableKind::Platform, "Alton");
    assert_eq!(name(&map, 1).as_deref(), Some("Alton"));
    set_element_name(&mut map, 1, 0, NameableKind::Platform, "Borden");
    assert_eq!(name(&map, 0).as_deref(), Some("Borden"));
    set_element_name(&mut map, 0, 0, NameableKind::Platform, "");
    assert_eq!(map.texts().count(), 0);
    set_element_name(&mut map, 20, 0, NameableKind::Platform, "Nowhere");
    assert_eq!(map.texts().count(), 0);
}
