use std::sync::Arc;

use super::*;
use crate::map::HomeView;
use crate::map::connectivity::clear_preferred_directions_along_path;
use crate::map::picture_files::png_file;
use crate::map::pictures::create_picture_image;
use crate::track::SignalAspect;

/// Records an edit, checks that it is undone and done again exactly, and leaves
/// the map as it was. Returns whether it recorded nothing.
fn round_trip(map: &mut RailMap, edit: impl FnOnce(&mut RailMap)) -> bool {
    let before = map.to_serialized();
    let ((), record) = map.recording(edit);
    let empty = record.is_empty();
    let after = map.to_serialized();
    let again = map.put_back(record);
    assert_eq!(map.to_serialized(), before);
    let back = map.put_back(again);
    assert_eq!(map.to_serialized(), after);
    map.put_back(back);
    assert_eq!(map.to_serialized(), before);
    empty
}

fn run(n: i32) -> RailMap {
    let mut map = new_map();
    for x in 0..n {
        straight(&mut map, x, 0);
    }
    map
}

fn platform_run() -> RailMap {
    let mut map = new_map();
    platforms(&mut map, &[0, 1, 2], 0);
    map
}

fn named_run() -> RailMap {
    let mut map = platform_run();
    map.create_add_link_text(0, 0, "Platform A", true, Font::new("Arial", 12.0));
    map
}

#[test]
fn what_changes_nothing_records_nothing() {
    let mut map = run(1);
    assert!(round_trip(&mut map, |m| {
        straight(m, 0, 0);
    }));
    assert!(round_trip(&mut map, |m| {
        m.add_platform(Platform::Left, 0, 0);
    }));
    let speed = track(&map, 0, 0).main_speed;
    let id = track_id(&map, 0, 0);
    assert!(round_trip(&mut map, |m| m.set_main_speed(id, speed)));
    assert!(round_trip(&mut map, |m| m.set_aspect(id, SignalAspect::Shunt)));
    let portal = add(&mut map, Subtype::Linked(LinkedType::LinkLeft), 3, 0);
    assert!(round_trip(&mut map, |m| m.add_level_crossing(3, 0)));
    assert!(round_trip(&mut map, |m| {
        m.connect_linked_tracks(portal, portal);
    }));
}

#[test]
fn placing_and_deleting_are_undone() {
    let mut map = new_map();
    assert!(!round_trip(&mut map, |m| {
        straight(m, 0, 0);
    }));
    assert_eq!(map.total_track(), 0);

    let mut map = run(2);
    let original = map.track_id_at(0, 0);
    round_trip(&mut map, |m| {
        m.delete_element(0, 0);
    });
    assert_eq!(map.track_id_at(0, 0), original);
    round_trip(&mut map, |m| {
        m.add_platform(Platform::Up, 0, 0);
    });
    assert!(!track(&map, 0, 0).has_platform());

    map.create_add_named_location(0, 0);
    let riding = map.named_location_at(0, 0);
    round_trip(&mut map, |m| {
        m.delete_element(0, 0);
    });
    assert_eq!(map.named_location_at(0, 0), riding);
    assert_eq!(map.track_id_at(0, 0), original);
    assert_eq!(map.riding_location(original.unwrap()), riding);
}

#[test]
fn a_broken_pair_of_portals_is_restored() {
    let mut map = portal_map();
    let (a, b) = (track_id(&map, 0, 0), track_id(&map, 3, 0));
    round_trip(&mut map, |m| {
        m.delete_element(0, 0);
    });
    assert_eq!(map.linked_partner(a), Some(b));
    assert_eq!(map.linked_partner(b), Some(a));
}

#[test]
fn a_shared_name_is_restored_to_every_element() {
    let mut map = named_run();
    let shared = name_id_at(&map, 0, 0);
    assert!(shared.is_some());
    round_trip(&mut map, |m| {
        m.delete_element(0, 0);
    });
    assert_eq!(map.texts().count(), 1);
    for x in 0..3 {
        assert_eq!(name_id_at(&map, x, 0), shared);
    }
}

#[test]
fn a_name_that_spreads_is_taken_back() {
    let mut map = platform_run();
    round_trip(&mut map, |m| {
        m.create_add_link_text(0, 0, "Platform A", true, Font::new("Arial", 12.0));
    });
    assert_eq!(map.texts().count(), 0);
    assert!((0..3).all(|x| name_id_at(&map, x, 0).is_none()));
}

#[test]
fn preferred_directions_come_back_in_their_order() {
    let mut map = run(3);
    let middle = track_id(&map, 1, 0);
    map.add_preferred_direction(middle, 3, 5);
    map.add_preferred_direction(middle, 5, 3);
    // why: deleting the neighbour prunes a pair from a track the delete never named.
    round_trip(&mut map, |m| {
        m.delete_element(2, 0);
    });
    round_trip(&mut map, |m| {
        m.remove_preferred_direction(middle, 3, 5);
    });
    round_trip(&mut map, |m| m.clear_preferred_directions(middle));
    let (a, b) = (track_id(&map, 0, 0), track_id(&map, 2, 0));
    round_trip(&mut map, |m| {
        clear_preferred_directions_along_path(m, a, b);
    });
    assert_eq!(track(&map, 1, 0).preferred_directions().len(), 2);
}

#[test]
fn labels_are_undone_without_being_replaced() {
    let mut map = new_map();
    round_trip(&mut map, |m| {
        text(m, 2.0, 3.0, "Depot");
    });
    let id = text(&mut map, 2.0, 3.0, "Depot");
    round_trip(&mut map, |m| m.change_delete_text(id, "Sidings", true));
    round_trip(&mut map, |m| m.change_delete_text(id, "", true));
    round_trip(&mut map, |m| {
        m.move_text(id, 9.0, 9.0);
    });
    round_trip(&mut map, |m| {
        m.edit_text(id, |t| {
            *t = crate::elements::Text::new(2.0, 3.0, "Depot", Font::new("Arial", 20.0));
        });
    });
    let label = map.text(id).unwrap();
    assert_eq!((label.location_x(), label.location_y()), (2.0, 3.0));
    assert_eq!(label.readable_text(), "Depot");
    assert_eq!(label.font().point_size, 12.0);
}

#[test]
fn every_figure_of_a_track_is_restored() {
    let mut map = new_map();
    let points = add(&mut map, Subtype::Switch(SwitchType::Switch1), 0, 0);
    map.set_main_speed(points, 40.0);
    round_trip(&mut map, |m| {
        m.set_main_speed(points, 70.0);
        m.set_main_length(points, 500.0);
        m.set_secondary_speed(points, 40.0);
        m.set_secondary_length(points, 250.0);
    });
    round_trip(&mut map, |m| m.restore_track_defaults(points));
    let plain = straight(&mut map, 3, 0);
    round_trip(&mut map, |m| m.set_platform2(plain, true));
    round_trip(&mut map, |m| m.add_level_crossing(3, 0));
    let signal = add(&mut map, Subtype::Signal(SignalType::SignalLeft), 5, 0);
    for aspect in SignalAspect::ALL {
        round_trip(&mut map, |m| m.set_aspect(signal, aspect));
    }
}

#[test]
fn pictures_are_restored_with_their_order_and_image() {
    let image = Arc::new(create_picture_image("a", &png_file(16, 16)).unwrap());
    let mut map = new_map();
    let first = map.add_picture(Arc::clone(&image), 0.0, 0.0).unwrap();
    map.add_picture(Arc::clone(&image), 5.0, 5.0).unwrap();
    round_trip(&mut map, |m| {
        m.move_picture(first, 1.0, 1.0);
    });
    round_trip(&mut map, |m| {
        m.delete_picture(first);
    });
    round_trip(&mut map, |m| {
        m.add_picture(Arc::clone(&image), 9.0, 9.0).unwrap();
    });
    let ids: Vec<_> = map.pictures().map(|(id, _)| id).collect();
    assert_eq!(ids[0], first);
    assert!(Arc::ptr_eq(map.picture(first).unwrap().image(), &image));
}

#[test]
fn the_home_view_is_restored() {
    let mut map = new_map();
    let home = HomeView {
        left: 0.0,
        bottom: 0.0,
        right: 10.0,
        top: 5.0,
    };
    round_trip(&mut map, |m| m.set_home(Some(home)));
    assert_eq!(map.home(), None);
    map.set_home(Some(home));
    assert!(round_trip(&mut map, |m| m.set_home(Some(home))));
    round_trip(&mut map, |m| m.set_home(None));
    assert_eq!(map.home(), Some(home));
}

fn random_area(random: &mut Random) -> MapArea {
    let (x, y) = (random.below(14), random.below(8));
    area(x, y, x + random.below(6), y + random.below(4))
}

fn random_edit(map: &mut RailMap, random: &mut Random) {
    let (x, y) = (random.below(14), random.below(8));
    let tracks: Vec<TrackId> = map.tracks().map(|(id, _)| id).collect();
    let labels: Vec<TextId> = map.texts().map(|(id, _)| id).collect();
    let pictures: Vec<_> = map.pictures().map(|(id, _)| id).collect();
    let font = Font::new("Arial", 12.0);
    match random.below(20) {
        0..=3 => {
            // why: a short run of plain track, so that stations and routes form.
            for dx in 0..random.below(4) + 1 {
                let _ = map.add_track(TrackData::new(random.subtype()), x + dx, y);
            }
        }
        4 => {
            delete_cell(map, x, y);
        }
        5 => delete_area(map, random_area(random)),
        6 => {
            let from = random_area(random);
            let mut piece = copy_area(map, from, true);
            if random.below(2) == 0 {
                piece = turn_piece(&piece, random.pick(Turn::ALL));
            }
            move_area(map, from, (x, y), &piece).unwrap();
        }
        7 => {
            let piece = copy_area(map, random_area(random), random.below(2) == 0);
            place_piece(map, &piece, (x, y)).unwrap();
        }
        8 => allow_both_directions(map, random_area(random)),
        9 => {
            let values = AreaValues {
                speed: Some(f64::from(random.below(90) + 10)),
                length: None,
            };
            set_area_values(map, random_area(random), values);
        }
        10 => {
            map.add_platform(random.pick(Platform::ALL), x, y);
        }
        11 => {
            map.create_add_named_location(x, y);
        }
        12 => {
            map.create_add_concourse(x, y);
        }
        13 => {
            map.add_parapet(random.pick(ParapetType::ALL), x, y);
        }
        14 => {
            let name = random.pick(&["Alton", "Barton", "Corby"]);
            if map.has_element_at(x, y) {
                map.create_add_link_text(x, y, name, true, font);
            } else {
                text(map, f64::from(x), f64::from(y), name);
            }
        }
        15 => {
            if !labels.is_empty() {
                let id = random.pick(&labels);
                match random.below(3) {
                    0 => {
                        map.delete_text(id);
                    }
                    1 => {
                        map.move_text(id, f64::from(x) + 0.25, f64::from(y));
                    }
                    _ => map.change_delete_text(id, "Derby", true),
                }
            }
        }
        16 => {
            if !tracks.is_empty() {
                let (a, b) = (random.pick(&tracks), random.pick(&tracks));
                if !map.connect_linked_tracks(a, b) {
                    set_preferred_directions_along_path(map, a, b);
                }
            }
        }
        17 => {
            let image = create_picture_image("a", &png_file(32, 16)).unwrap();
            map.add_picture(Arc::new(image), f64::from(x), f64::from(y))
                .unwrap();
        }
        18 => {
            if !pictures.is_empty() {
                let id = random.pick(&pictures);
                map.move_picture(id, f64::from(x), f64::from(y));
            }
        }
        _ => {
            let home = HomeView {
                left: f64::from(x),
                bottom: f64::from(y),
                right: f64::from(x + 5),
                top: f64::from(y + 5),
            };
            map.set_home(Some(home));
        }
    }
}

#[test]
fn many_random_edits_are_all_undone_and_done_again() {
    for seed in [1, 0x2545_f491_4f6c_dd1d, 0x9e37_79b9_7f4a_7c15] {
        let mut random = Random(seed);
        let mut map = new_map();
        let mut states = vec![map.to_serialized()];
        let mut records = Vec::new();
        for _ in 0..400 {
            let ((), record) = map.recording(|map| random_edit(map, &mut random));
            records.push(record);
            states.push(map.to_serialized());
        }
        let changed = states.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changed > 200, "seed {seed} changed the map {changed} times");
        let mut redo = Vec::new();
        for (step, record) in records.into_iter().enumerate().rev() {
            redo.push(map.put_back(record));
            assert_eq!(map.to_serialized(), states[step], "seed {seed} undo {step}");
        }
        for (step, record) in redo.into_iter().rev().enumerate() {
            map.put_back(record);
            assert_eq!(
                map.to_serialized(),
                states[step + 1],
                "seed {seed} redo {step}"
            );
        }
        // why: the file says nothing of the index of cells, which must follow too.
        for (id, t) in map.tracks() {
            assert_eq!(map.track_id_at(t.x, t.y), Some(id));
        }
    }
}
