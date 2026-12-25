use super::*;
use crate::elements::{Font, Text};
use crate::enums::{ExitType, Platform, StraightType};
use crate::map::connectivity::set_preferred_directions_along_path;
use crate::map::{NamedRef, RailMap};
use crate::track::{Subtype, TrackData};

const NONE: [&str; 0] = [];
/// why: not the app's scale of 1, so a place where the conversion was forgotten shows.
const CELL: i32 = 16;

/// An exit at (-1, 0) to an exit at (5, 0), with platforms named Ashfield at (1, 0) and Barton at (3, 0).
fn railway() -> RailMap {
    let mut map = RailMap::new();
    let mut put = |subtype, gx: i32| {
        map.add_track(TrackData::new(subtype), gx * CELL, 0)
            .unwrap();
    };
    put(Subtype::Exit(ExitType::ExitLeft), -1);
    for gx in 0..=4 {
        put(Subtype::Straight(StraightType::StraightH), gx);
    }
    put(Subtype::Exit(ExitType::ExitRight), 5);
    for (gx, name) in [(1, "Ashfield"), (3, "Barton")] {
        map.add_platform(Platform::Up, gx * CELL, 0);
        let font = Font::new("sans-serif", 12.0);
        let text = map.add_text(Text::new(f64::from(gx * CELL), 0.0, name, font));
        let id = map.track_id_at(gx * CELL, 0).unwrap();
        assert!(map.set_name(NamedRef::Track(id), Some(text)));
    }
    map
}

fn complete_railway() -> RailMap {
    let mut map = railway();
    let left = map.track_id_at(-CELL, 0).unwrap();
    let right = map.track_id_at(5 * CELL, 0).unwrap();
    set_preferred_directions_along_path(&mut map, left, right).unwrap();
    set_preferred_directions_along_path(&mut map, right, left).unwrap();
    map
}

fn start(rear: [i32; 2], front: [i32; 2]) -> Value {
    json!({ "kind": "startNew", "time": t("06:00"),
        "rear": { "gx": rear[0], "gy": rear[1] }, "front": { "gx": front[0], "gy": front[1] } })
}

fn start_at(rear: i32, front: i32) -> Value {
    start([rear, 0], [front, 0])
}

fn stay() -> Value {
    json!({ "kind": "finishRemainHere" })
}

fn one_service(list: Value) -> Timetable {
    timetable(vec![service(
        json!({ "ref": "1A01", "train": train(), "actions": list }),
    )])
}

fn two_service_timetable() -> Timetable {
    serde_json::from_value(two_services()).unwrap()
}

fn on(map: &RailMap, list: Value) -> Vec<&'static str> {
    codes(&validate_timetable_against_map(&one_service(list), map))
}

#[test]
fn reports_nothing_on_the_railway_it_was_written_for() {
    let issues = validate_timetable_against_map(&two_service_timetable(), &complete_railway());
    assert_eq!(issues, []);
}

#[test]
fn a_stop_or_pass_is_at_a_place_on_the_railway() {
    let map = complete_railway();
    let stop = json!({ "kind": "stop", "location": "Camford", "arrive": t("06:10") });
    let tt = one_service(json!([start_at(0, 1), stop, stay()]));
    let issues = validate_timetable_against_map(&tt, &map);
    assert_eq!(codes(&issues), ["unknown-location"]);
    assert_eq!(issues[0].service_ref.as_deref(), Some("1A01"));
    assert_eq!(issues[0].action_index, Some(1));

    let pass = |name: &str| json!({ "kind": "pass", "location": name, "time": t("06:10") });
    let passing = |name: &str| on(&map, json!([start_at(0, 1), pass(name), stay()]));
    assert_eq!(passing("Camford"), ["unknown-location"]);
    assert_eq!(passing(" Barton\u{feff}"), NONE);
}

#[test]
fn renaming_a_platform_invalidates_the_services_booked_to_it() {
    let mut map = complete_railway();
    let barton = map.track_id_at(3 * CELL, 0).unwrap();
    let label = Text::new(0.0, 0.0, "Barchester", Font::new("sans-serif", 12.0));
    let text = map.add_text(label);
    assert!(map.set_name(NamedRef::Track(barton), Some(text)));
    let issues = validate_timetable_against_map(&two_service_timetable(), &map);
    assert_eq!(codes(&issues), ["unknown-location"]);
}

#[test]
fn a_train_starts_on_two_joined_cells() {
    let map = complete_railway();
    for (start, expected) in [
        (start_at(0, 1), &[][..]),
        (start([0, 9], [1, 9]), &["start-not-track"]),
        (start_at(1, 1), &["start-same-cell"]),
        (start_at(0, 3), &["start-not-adjacent"]),
        (start_at(4, 5), &["start-on-exit"]),
        (start_at(5, 4), &[]),
    ] {
        assert_eq!(on(&map, json!([start, stay()])), expected, "{start}");
    }
}

#[test]
fn a_train_cannot_start_on_a_level_crossing() {
    let mut map = complete_railway();
    map.add_level_crossing(0, 0);
    let found = on(&map, json!([start_at(0, 1), stay()]));
    assert!(found.contains(&"start-on-level-crossing"), "{found:?}");
}

#[test]
fn track_side_by_side_is_not_joined() {
    let mut map = railway();
    let vertical = TrackData::new(Subtype::Straight(StraightType::StraightV));
    map.add_track(vertical, 2 * CELL, CELL).unwrap();
    let found = on(&map, json!([start([2, 0], [2, 1]), stay()]));
    assert!(found.contains(&"start-not-joined"), "{found:?}");
}

#[test]
fn a_train_joins_another_only_at_a_place() {
    let map = complete_railway();
    let join_from = |rear, front| {
        let join = json!({ "kind": "finishJoin", "time": t("06:10"), "otherRef": "1B01" });
        on(&map, json!([start_at(rear, front), join]))
    };
    assert_eq!(join_from(0, 1), NONE);
    assert_eq!(join_from(3, 4), NONE);
    assert!(join_from(4, 5).contains(&"join-needs-stop"));
    assert_eq!(join_from(-1, 0), ["join-needs-stop"]);
}

#[test]
fn a_service_leaves_at_an_exit() {
    let map = complete_railway();
    let leaving = |exits: Value| {
        let exit = json!({ "kind": "finishExit", "time": t("06:30"), "exits": exits });
        on(&map, json!([start_at(0, 1), exit]))
    };
    assert_eq!(leaving(json!([{ "gx": 5, "gy": 0 }])), NONE);
    assert_eq!(leaving(json!([])), ["no-exit"]);
    assert_eq!(leaving(json!([{ "gx": 9, "gy": 9 }])), ["exit-not-track"]);
    assert_eq!(leaving(json!([{ "gx": 3, "gy": 0 }])), ["exit-not-exit"]);
}

#[test]
fn warns_when_the_railway_is_not_complete() {
    let issues = validate_timetable_against_map(&two_service_timetable(), &railway());
    assert_eq!(codes(&issues), ["railway-incomplete"]);
    assert_eq!(issues[0].severity, Severity::Warning);
}

#[test]
fn every_place_is_unknown_on_an_empty_map() {
    let issues = validate_timetable_against_map(&two_service_timetable(), &RailMap::new());
    let found = codes(&issues);
    assert_eq!(
        found.iter().filter(|c| **c == "unknown-location").count(),
        3
    );
}

#[test]
fn checks_the_timetable_alone_first_and_then_on_the_railway() {
    let map = complete_railway();
    let calling = |stop: Value| one_service(json!([start_at(0, 1), stop, stay()]));
    let timed = calling(json!({ "kind": "stop", "location": "Camford", "arrive": t("06:10") }));
    assert_eq!(validate_timetable(&timed, None), []);
    assert_eq!(
        codes(&validate_timetable(&timed, Some(&map))),
        ["unknown-location"]
    );
    let untimed = calling(json!({ "kind": "stop", "location": "Camford" }));
    assert_eq!(
        codes(&validate_timetable(&untimed, Some(&map))),
        ["stop-without-time", "unknown-location"]
    );
}
