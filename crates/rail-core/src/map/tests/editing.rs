use super::*;
use crate::enums::{
    BridgeUnderpassType, BufferType, CrossoverType, CurvedType, DirectedType, ExitType,
    FlyoverType, ParapetType, SignalType, SwitchType,
};
use crate::error::RailwayError;
use crate::track::TrackKind;

fn one_of_each() -> [Subtype; 11] {
    [
        Subtype::Straight(StraightType::StraightH),
        Subtype::Directed(DirectedType::DirectedLeft),
        Subtype::Curved(CurvedType::Curve1),
        Subtype::Linked(LinkedType::LinkLeft),
        Subtype::Exit(ExitType::ExitLeft),
        Subtype::Buffer(BufferType::BufferLeft),
        Subtype::Signal(SignalType::SignalLeft),
        Subtype::BridgeUnderpass(BridgeUnderpassType::Bridge1),
        Subtype::Switch(SwitchType::Switch1),
        Subtype::Crossover(CrossoverType::Crossover1),
        Subtype::Flyover(FlyoverType::Flyover1),
    ]
}

#[test]
fn a_new_map_is_empty() {
    let map = RailMap::new();
    assert_eq!(map.image_size(), 16.0);
    assert_eq!(map.total_track(), 0);
    assert_eq!(map.tracks().count(), 0);
    assert_eq!(map.named_locations().count(), 0);
    assert_eq!(map.concourses().count(), 0);
    assert_eq!(map.parapets().count(), 0);
    assert_eq!(texts(&map), 0);
    assert_eq!(map.home(), None);
}

#[test]
fn the_image_size_can_be_set() {
    let mut map = RailMap::new();
    map.set_image_size(32.0);
    assert_eq!(map.image_size(), 32.0);
}

#[test]
fn every_kind_of_track_can_be_added() {
    let mut map = RailMap::new();
    for (subtype, x) in one_of_each().into_iter().zip((0..).step_by(16)) {
        let id = add(&mut map, subtype, x, 0);
        assert_eq!(map.tracks_of_kind(subtype.kind()).count(), 1);
        assert_eq!(map.track_id_at(x, 0), Some(id));
        assert_eq!(map.track(id).unwrap().subtype(), subtype);
        assert!(map.has_track_at(x, 0) && map.has_element_at(x, 0));
    }
    assert_eq!(map.total_track(), 11);
    assert_eq!(map.tracks().count(), 11);
}

#[test]
fn adding_the_same_track_again_is_ignored() {
    let mut map = RailMap::new();
    let first = straight_h(&mut map, 0, 0);
    assert_eq!(straight_h(&mut map, 0, 0), first);
    assert_eq!(map.total_track(), 1);
}

#[test]
fn adding_other_track_on_a_taken_cell_is_refused() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    let curve = data(Subtype::Curved(CurvedType::Curve1));
    assert_eq!(
        map.add_track(curve, 0, 0),
        Err(RailwayError::ElementAlreadyExists { x: 0, y: 0 })
    );
}

#[test]
fn refuses_track_on_a_cell_a_concourse_holds() {
    let mut map = RailMap::new();
    map.create_add_concourse(0, 0);
    let curve = data(Subtype::Curved(CurvedType::Curve1));
    let error = map.add_track(curve, 0, 0).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("a non-track element already exists")
    );
    assert_eq!(map.track_id_at(0, 0), None);
}

#[test]
fn other_elements_are_listed_and_are_not_track() {
    let mut map = RailMap::new();
    map.create_add_named_location(0, 0);
    map.create_add_concourse(16, 0);
    map.add_parapet(ParapetType::Parapet1, 32, 0);
    assert_eq!(map.named_locations().count(), 1);
    assert_eq!(map.concourses().count(), 1);
    assert_eq!(map.parapets().count(), 1);
    assert_eq!(map.total_track(), 0);
}

#[test]
fn tracks_are_listed_kind_by_kind_in_the_order_kinds_first_came() {
    let mut map = RailMap::new();
    let curve = add(&mut map, Subtype::Curved(CurvedType::Curve1), 0, 0);
    let first = straight_h(&mut map, 1, 0);
    let second = straight_h(&mut map, 2, 0);
    let order = |map: &RailMap| map.tracks().map(|(id, _)| id).collect::<Vec<_>>();
    assert_eq!(order(&map), [curve, first, second]);

    // why: an emptied kind keeps its place.
    assert!(map.delete_element(0, 0));
    let again = add(&mut map, Subtype::Curved(CurvedType::Curve1), 0, 0);
    assert_ne!(again, curve);
    assert_eq!(order(&map), [again, first, second]);
}

#[test]
fn an_id_is_never_used_again() {
    let mut map = RailMap::new();
    let old = straight_h(&mut map, 0, 0);
    map.clear_all();
    let new = straight_h(&mut map, 0, 0);
    assert_ne!(old, new);
    assert!(map.track(old).is_none());
}

#[test]
fn existence_checks_for_names() {
    let mut map = RailMap::new();
    assert!(!map.has_element_at(100, 100));
    assert!(map.can_add_named_location(100, 100));

    let straight = straight_h(&mut map, 0, 0);
    assert!(map.can_add_named_location(0, 0));
    map.set_platform1(straight, true);
    assert!(!map.can_add_named_location(0, 0));

    add(
        &mut map,
        Subtype::Straight(StraightType::StraightLeftUp),
        16,
        0,
    );
    assert!(!map.can_add_named_location(16, 0));
}

#[test]
fn pairing_makes_both_ends_linked() {
    let mut map = RailMap::new();
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    let b = linked(&mut map, LinkedType::LinkRight, 16, 0);
    assert!(map.connect_linked_tracks(a, b));
    assert_eq!(map.linked_partner(a), Some(b));
    assert_eq!(map.linked_partner(b), Some(a));
}

#[test]
fn a_track_cannot_be_paired_with_itself_or_plain_track() {
    let mut map = RailMap::new();
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    let plain = straight_h(&mut map, 16, 0);
    assert!(!map.connect_linked_tracks(a, a));
    assert!(!map.connect_linked_tracks(a, plain));
    assert!(!map.is_linked(a));
}

#[test]
fn pairing_across_two_pairs_clears_both_old_links() {
    let mut map = RailMap::new();
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    let x = linked(&mut map, LinkedType::LinkRight, 16, 0);
    let b = linked(&mut map, LinkedType::LinkLeft, 0, 16);
    let y = linked(&mut map, LinkedType::LinkRight, 16, 16);
    map.connect_linked_tracks(a, x);
    map.connect_linked_tracks(b, y);
    map.connect_linked_tracks(a, b);
    assert_eq!(map.linked_partner(a), Some(b));
    assert_eq!(map.linked_partner(b), Some(a));
    assert_eq!(map.linked_partner(x), None);
    assert_eq!(map.linked_partner(y), None);
}

#[test]
fn pairing_the_same_two_again_keeps_them_paired() {
    let mut map = RailMap::new();
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    let b = linked(&mut map, LinkedType::LinkRight, 16, 0);
    map.connect_linked_tracks(a, b);
    map.connect_linked_tracks(a, b);
    assert_eq!(map.linked_partner(a), Some(b));
    assert_eq!(map.linked_partner(b), Some(a));
}

#[test]
fn pairing_a_used_end_with_a_free_one_frees_only_the_old_partner() {
    let mut map = RailMap::new();
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    let x = linked(&mut map, LinkedType::LinkRight, 16, 0);
    let b = linked(&mut map, LinkedType::LinkLeft, 0, 16);
    map.connect_linked_tracks(a, x);
    map.connect_linked_tracks(a, b);
    assert_eq!(map.linked_partner(a), Some(b));
    assert_eq!(map.linked_partner(b), Some(a));
    assert!(!map.is_linked(x));
}

#[test]
fn all_linked_tracks_linked() {
    let mut map = RailMap::new();
    assert!(map.all_linked_tracks_linked());
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    assert!(!map.all_linked_tracks_linked());
    let b = linked(&mut map, LinkedType::LinkRight, 16, 0);
    assert!(!map.all_linked_tracks_linked());
    map.connect_linked_tracks(a, b);
    assert!(map.all_linked_tracks_linked());
}

#[test]
fn deleting_a_track_takes_it_off_the_list() {
    let mut map = RailMap::new();
    straight_h(&mut map, 0, 0);
    assert!(map.delete_element(0, 0));
    assert_eq!(map.total_track(), 0);
    assert_eq!(map.tracks_of_kind(TrackKind::Straight).count(), 0);
}

#[test]
fn deleting_the_other_elements() {
    let mut map = RailMap::new();
    map.create_add_named_location(0, 0);
    map.create_add_concourse(16, 0);
    map.add_parapet(ParapetType::Parapet1, 32, 0);
    for x in [0, 16, 32] {
        assert!(map.delete_element(x, 0));
        assert!(!map.has_element_at(x, 0));
    }
    assert_eq!(map.named_locations().count(), 0);
    assert_eq!(map.concourses().count(), 0);
    assert_eq!(map.parapets().count(), 0);
    assert!(!map.delete_element(999, 999));
}

#[test]
fn deleting_a_linked_track_frees_its_partner() {
    let mut map = RailMap::new();
    let a = linked(&mut map, LinkedType::LinkLeft, 0, 0);
    let b = linked(&mut map, LinkedType::LinkRight, 16, 0);
    map.connect_linked_tracks(a, b);
    map.delete_element(0, 0);
    assert!(!map.is_linked(b));
}

#[test]
fn a_named_location_rides_on_its_track() {
    let mut map = RailMap::new();
    let track = straight_h(&mut map, 0, 0);
    map.create_add_named_location(0, 0);
    let location = map.named_location_at(0, 0).unwrap();
    assert_eq!(map.track_id_at(0, 0), Some(track));
    assert_eq!(map.riding_location(track), Some(location));
    assert_eq!(
        map.named_element_at(0, 0),
        Some(NamedRef::NamedLocation(location))
    );
    assert!(map.has_element_excluding_track(0, 0));
    map.create_add_named_location(0, 0);
    assert_eq!(map.named_locations().count(), 1);
}

#[test]
fn deleting_a_location_on_track_leaves_the_track() {
    let mut map = RailMap::new();
    let track = straight_h(&mut map, 0, 0);
    map.create_add_named_location(0, 0);
    assert!(map.delete_element(0, 0));
    assert_eq!(map.named_location_at(0, 0), None);
    assert_eq!(map.named_locations().count(), 0);
    assert_eq!(map.track_id_at(0, 0), Some(track));
    assert_eq!(map.riding_location(track), None);
    assert!(map.delete_element(0, 0));
    assert_eq!(map.track_id_at(0, 0), None);
}

#[test]
fn deleting_named_track_takes_its_label() {
    let mut map = RailMap::new();
    let track = straight_h(&mut map, 0, 0);
    let text = map.create_add_text(0.0, 0.0, "Platform A", font());
    assert!(map.set_name(NamedRef::Track(track), Some(text)));
    map.delete_element(0, 0);
    assert_eq!(texts(&map), 0);
}

#[test]
fn text_can_be_found_moved_and_deleted() {
    let mut map = RailMap::new();
    assert_eq!(map.text_at(100.0, 100.0), None);
    let id = map.create_add_text(0.0, 0.0, "Station", font());
    assert_eq!(map.text_at(0.0, 0.0), Some(id));
    assert_eq!(map.text(id).unwrap().readable_text(), "Station");
    assert!(map.move_text(id, 50.0, 50.0));
    let text = map.text(id).unwrap();
    assert_eq!((text.location_x(), text.location_y()), (50.0, 50.0));
    assert_eq!((text.editable_x(), text.editable_y()), (62.0, 62.0));
    assert!(map.delete_text(id));
    assert!(!map.delete_text(id));
    assert_eq!(texts(&map), 0);
}

#[test]
fn a_deleted_label_cannot_be_linked() {
    let mut map = RailMap::new();
    map.add_concourse(0, 0);
    let text = map.create_add_text(0.0, 0.0, "Gone", font());
    map.delete_text(text);
    let concourse = NamedRef::Concourse(map.concourse_at(0, 0).unwrap());
    assert!(!map.set_name(concourse, Some(text)));
    assert!(!map.is_named(concourse));
}

#[test]
fn only_typed_names_make_labels() {
    let mut map = RailMap::new();
    assert_eq!(map.create_add_link_text(0, 0, "", true, font()), None);
    assert_eq!(map.create_add_link_text(0, 0, " test", true, font()), None);
    assert_eq!(map.create_add_link_text(0, 0, "No", false, font()), None);
    assert_eq!(texts(&map), 0);
    assert!(
        map.create_add_link_text(0, 0, "Platform A", true, font())
            .is_some()
    );
    assert_eq!(texts(&map), 1);
}

#[test]
fn lookups_find_only_what_is_there() {
    let mut map = RailMap::new();
    assert_eq!(map.track_at(0, 0), None);
    let straight = straight_h(&mut map, 0, 0);
    add(&mut map, Subtype::Curved(CurvedType::Curve1), 16, 0);
    assert_eq!(map.element_at(0, 0), Some(ElementRef::Track(straight)));
    assert!(map.track_at(16, 0).is_some());
    assert_eq!(map.platform_track_at(0, 0), Some(straight));
    assert_eq!(map.platform_track_at(16, 0), None);

    map.add_concourse(0, 16);
    map.add_parapet(ParapetType::Parapet1, 16, 16);
    let concourse = map.concourse_at(0, 16).unwrap();
    assert_eq!(
        map.named_element_at(0, 16),
        Some(NamedRef::Concourse(concourse))
    );
    assert_eq!(map.named_element_at(16, 16), None);
    assert_eq!(map.named_element_at(32, 16), None);
    assert!(map.parapet_at(16, 16).is_some());
    assert_eq!(map.parapet_at(32, 16), None);
}
