//! The railways and services the analysis tests are built from.

use serde_json::{Value, json};

use super::*;
use crate::elements::{Font, Text};
use crate::map::connectivity::set_preferred_directions_along_path;
use crate::map::{NamedRef, TrackId};
use crate::timetable::{Cell, Service, create_empty_timetable, format_sim_time, parse_sim_time};
use crate::track::{Subtype, TrackData, TrackDataOptions};

mod clashes;
mod directions;
mod facing_buffers;
mod occupancy;
mod platforms;

/// why: not the app's scale of 1, so a place where the conversion was forgotten shows.
const CELL: i32 = 16;

fn new_map() -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(f64::from(CELL));
    map
}

fn place(map: &mut RailMap, gx: i32, gy: i32, subtype: Subtype, platform: bool) -> TrackId {
    let options = TrackDataOptions {
        platform1: platform,
        ..TrackDataOptions::default()
    };
    map.add_track(
        TrackData::with_options(subtype, options),
        gx * CELL,
        gy * CELL,
    )
    .unwrap()
}

fn id_at(map: &RailMap, gx: i32, gy: i32) -> TrackId {
    map.track_id_at(gx * CELL, gy * CELL).unwrap()
}

/// One shared label across `gxs` on a row, the way the editor names a station.
fn name_cells(map: &mut RailMap, gxs: &[i32], name: &str, gy: i32) {
    let at = (f64::from(gxs[0] * CELL), f64::from(gy * CELL));
    let text = map.add_text(Text::new(at.0, at.1, name, Font::new("sans-serif", 12.0)));
    for &gx in gxs {
        let id = id_at(map, gx, gy);
        assert!(map.set_name(NamedRef::Track(id), Some(text)));
    }
}

fn direct(map: &mut RailMap, from: (i32, i32), to: (i32, i32)) {
    let (from, to) = (id_at(map, from.0, from.1), id_at(map, to.0, to.1));
    set_preferred_directions_along_path(map, from, to).unwrap();
}

/// A straight railway, directed both ways: `X` an exit, `-` plain, `P` a platform, `]` buffers.
fn line(tokens: &str, names: &[(i32, &str)]) -> RailMap {
    use crate::enums::{BufferType, ExitType, StraightType};
    let mut map = new_map();
    let last = i32::try_from(tokens.len()).unwrap() - 1;
    let straight = Subtype::Straight(StraightType::StraightH);
    for (gx, token) in (0..).zip(tokens.chars()) {
        let (subtype, platform) = match token {
            'X' if gx == 0 => (Subtype::Exit(ExitType::ExitLeft), false),
            'X' => (Subtype::Exit(ExitType::ExitRight), false),
            '-' => (straight, false),
            'P' => (straight, true),
            ']' => (Subtype::Buffer(BufferType::BufferRight), false),
            _ => panic!("no track for {token}"),
        };
        place(&mut map, gx, 0, subtype, platform);
    }
    for &(gx, name) in names {
        name_cells(&mut map, &[gx], name, 0);
    }
    direct(&mut map, (0, 0), (last, 0));
    direct(&mut map, (last, 0), (0, 0));
    map
}

fn t(text: &str) -> f64 {
    parse_sim_time(text).unwrap()
}

fn cell(gx: i32) -> Value {
    json!({ "gx": gx, "gy": 0 })
}

fn at(gx: i32) -> Cell {
    Cell { gx, gy: 0 }
}

fn timetable(services: &[Value]) -> Timetable {
    let services: Vec<Service> = serde_json::from_value(json!(services)).unwrap();
    Timetable {
        services,
        ..create_empty_timetable(t("05:00"))
    }
}

fn moving() -> Value {
    json!({ "startSpeedKmh": 50, "maxSpeedKmh": 100, "massTonnes": 100,
        "brakeForceTonnes": 50, "powerKw": 500 })
}

fn service(reference: &str, actions: &[Value]) -> Value {
    json!({ "ref": reference, "actions": actions })
}

fn train(reference: &str, actions: &[Value]) -> Value {
    json!({ "ref": reference, "train": moving(), "actions": actions })
}

fn repeated(mut service: Value, minutes: u32) -> Value {
    service["repeat"] = json!({ "intervalMinutes": minutes, "headcodeIncrement": 0, "count": 1 });
    service
}

fn enters(time: &str, rear: i32, front: i32) -> Value {
    json!({ "kind": "startNew", "time": t(time), "rear": cell(rear), "front": cell(front) })
}

fn arrives(location: &str, time: &str) -> Value {
    json!({ "kind": "stop", "location": location, "arrive": t(time) })
}

fn departs(location: &str, time: &str) -> Value {
    json!({ "kind": "stop", "location": location, "depart": t(time) })
}

fn calls(location: &str, arrive: &str, depart: &str) -> Value {
    json!({ "kind": "stop", "location": location, "arrive": t(arrive), "depart": t(depart) })
}

fn passes(location: &str, time: &str) -> Value {
    json!({ "kind": "pass", "location": location, "time": t(time) })
}

fn exits(time: &str, gx: i32) -> Value {
    json!({ "kind": "finishExit", "time": t(time), "exits": [cell(gx)] })
}

/// An action that has only a time and perhaps a reference under `key`.
fn timed(kind: &str, time: &str) -> Value {
    json!({ "kind": kind, "time": t(time) })
}

fn linked(kind: &str, time: &str, key: &str, reference: &str) -> Value {
    let mut action = timed(kind, time);
    action[key] = json!(reference);
    action
}

fn stays() -> Value {
    json!({ "kind": "finishRemainHere" })
}

const SAME_MINUTE: ClashRanges = ClashRanges {
    arrivals: 0,
    departures: 0,
};

fn clock(time: f64) -> String {
    format_sim_time(time, false)
}
