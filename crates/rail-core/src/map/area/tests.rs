//! Tests of area editing.

mod copy;
mod delete;
mod pictures;
mod turn;
mod undo;

use super::*;
use crate::elements::Font;
use crate::enums::{
    BridgeUnderpassType, CrossoverType, DirectedType, ExitType, LinkedType, ParapetType, Platform,
    SignalType, StraightType, SwitchType,
};
use crate::map::connectivity::set_preferred_directions_along_path;
use crate::track::{Subtype, TrackData};

const STRAIGHT: Subtype = Subtype::Straight(StraightType::StraightH);

fn new_map() -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    map
}

fn area(x1: i32, y1: i32, x2: i32, y2: i32) -> MapArea {
    MapArea::between(x1, y1, x2, y2)
}

fn add(map: &mut RailMap, subtype: Subtype, x: i32, y: i32) -> TrackId {
    map.add_track(TrackData::new(subtype), x, y).unwrap()
}

fn straight(map: &mut RailMap, x: i32, y: i32) -> TrackId {
    add(map, STRAIGHT, x, y)
}

fn track(map: &RailMap, x: i32, y: i32) -> &Track {
    map.track_at(x, y).unwrap()
}

fn track_id(map: &RailMap, x: i32, y: i32) -> TrackId {
    map.track_id_at(x, y).unwrap()
}

fn direct(map: &mut RailMap, from: (i32, i32), to: (i32, i32)) {
    let (a, b) = (track_id(map, from.0, from.1), track_id(map, to.0, to.1));
    set_preferred_directions_along_path(map, a, b).unwrap();
}

fn text(map: &mut RailMap, x: f64, y: f64, name: &str) -> TextId {
    map.create_add_text(x, y, name, Font::new("Arial", 12.0))
}

fn name_id_at(map: &RailMap, x: i32, y: i32) -> Option<TextId> {
    map.name_of(map.named_element_at(x, y)?)
}

fn name_at(map: &RailMap, x: i32, y: i32) -> Option<String> {
    Some(map.text(name_id_at(map, x, y)?)?.readable_text().to_owned())
}

fn labels(map: &RailMap) -> Vec<String> {
    map.texts()
        .map(|(_, t)| t.readable_text().to_owned())
        .collect()
}

fn platforms(map: &mut RailMap, xs: &[i32], y: i32) {
    for &x in xs {
        straight(map, x, y);
        map.add_platform(Platform::Up, x, y);
    }
}

fn station_at(map: &mut RailMap, xs: &[i32], y: i32, name: &str, label: (f64, f64)) {
    platforms(map, xs, y);
    let id = text(map, label.0, label.1, name);
    map.link_local_text(xs[0], y, id);
}

fn station(map: &mut RailMap, xs: &[i32], y: i32, name: &str) {
    station_at(map, xs, y, name, (f64::from(xs[0]), f64::from(y + 2)));
}

/// A line with directions from exit to exit through a station, a signal, points, a crossing and a siding name.
fn busy_map() -> RailMap {
    let mut map = new_map();
    add(&mut map, Subtype::Exit(ExitType::ExitLeft), 0, 0);
    station_at(&mut map, &[1, 2, 3, 4], 0, "Alton", (2.375, 2.25));
    map.create_add_concourse(2, 1);
    let signal = add(&mut map, Subtype::Signal(SignalType::SignalRight), 5, 0);
    map.set_aspect(signal, crate::track::SignalAspect::TwoAspect);
    let points = add(&mut map, Subtype::Switch(SwitchType::SwitchTight1), 6, 0);
    map.set_main_speed(points, 80.0);
    map.set_main_length(points, 150.0);
    map.set_secondary_speed(points, 40.0);
    map.set_secondary_length(points, 60.0);
    straight(&mut map, 7, 0);
    map.add_level_crossing(7, 0);
    straight(&mut map, 8, 0);
    map.create_add_named_location(8, 0);
    let siding = text(&mut map, 8.0, -1.0, "Siding");
    map.link_local_text(8, 0, siding);
    add(&mut map, Subtype::Exit(ExitType::ExitRight), 9, 0);
    direct(&mut map, (0, 0), (9, 0));
    map.add_parapet(ParapetType::Parapet3, 3, 1);
    text(&mut map, 6.5, 1.25, "note");
    map
}

fn portal_map() -> RailMap {
    let mut map = new_map();
    let a = add(&mut map, Subtype::Linked(LinkedType::LinkRight), 0, 0);
    let b = add(&mut map, Subtype::Linked(LinkedType::LinkLeft), 3, 0);
    map.connect_linked_tracks(a, b);
    map
}

/// Two lines joined by a pair of portals, directed from end to end.
fn linked_line() -> RailMap {
    let mut map = new_map();
    add(&mut map, Subtype::Exit(ExitType::ExitLeft), 0, 0);
    add(&mut map, Subtype::Exit(ExitType::ExitRight), 4, 3);
    for y in [0, 3] {
        straight(&mut map, 1, y);
        add(&mut map, Subtype::Signal(SignalType::SignalRight), 2, y);
        straight(&mut map, 3, y);
    }
    let a = add(&mut map, Subtype::Linked(LinkedType::LinkRight), 4, 0);
    let b = add(&mut map, Subtype::Linked(LinkedType::LinkLeft), 0, 3);
    map.connect_linked_tracks(a, b);
    direct(&mut map, (0, 0), (4, 3));
    map
}

/// why: placing a piece adds its contents at the end of the map's lists, so two equal maps can list and number the same things differently.
fn unordered(saved: &SerializedMap) -> [Vec<String>; 5] {
    let label = |i: Option<usize>| format!("{:?}", i.map(|i| &saved.texts[i]));
    let named =
        |e: &crate::map::SerializedNamedElement| format!("{},{} {}", e.x, e.y, label(e.text_index));
    let mut lists = [
        saved
            .tracks
            .iter()
            .map(|t| {
                let bare = SerializedTrack {
                    text_index: None,
                    ..t.clone()
                };
                format!("{bare:?} {}", label(t.text_index))
            })
            .collect(),
        saved.named_locations.iter().map(named).collect(),
        saved.concourses.iter().map(named).collect(),
        saved.parapets.iter().map(|p| format!("{p:?}")).collect(),
        saved
            .texts
            .iter()
            .map(|t| format!("{t:?}"))
            .collect::<Vec<_>>(),
    ];
    for list in &mut lists {
        list.sort();
    }
    lists
}

/// A small seeded generator (xorshift), so that a failure can be run again.
struct Random(u64);

impl Random {
    fn below(&mut self, n: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i32::try_from(self.0 % u64::from(n.unsigned_abs())).unwrap()
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[usize::try_from(self.below(i32::try_from(from.len()).unwrap())).unwrap()]
    }

    fn subtype(&mut self) -> Subtype {
        // why: mostly plain track, so that lines form and directions can be set.
        if self.below(2) == 0 {
            return STRAIGHT;
        }
        let kind = self.pick(crate::track::TrackKind::ALL);
        self.pick(&Subtype::of_kind(kind))
    }
}
