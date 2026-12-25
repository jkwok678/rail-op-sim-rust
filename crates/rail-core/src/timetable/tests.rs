use serde_json::{Value, json};

use super::*;

mod expand_repeats;
mod lists;
mod properties;
mod run_limit;
mod schema;
mod services;
mod time;
mod validate;
mod validate_map;
mod working_lines;
mod workings;

fn t(text: &str) -> SimTime {
    parse_sim_time(text).unwrap()
}

fn action(value: Value) -> Action {
    serde_json::from_value(value).unwrap()
}

fn actions(values: Value) -> Vec<Action> {
    serde_json::from_value(values).unwrap()
}

fn service(value: Value) -> Service {
    serde_json::from_value(value).unwrap()
}

fn timetable(services: Vec<Service>) -> Timetable {
    Timetable {
        services,
        ..create_empty_timetable(t("05:00"))
    }
}

fn refs(timetable: &Timetable) -> Vec<&str> {
    timetable
        .services
        .iter()
        .map(|s| s.reference.as_str())
        .collect()
}

fn codes(issues: &[TimetableIssue]) -> Vec<&'static str> {
    issues.iter().map(|issue| issue.code.as_str()).collect()
}

fn structure_codes(timetable: &Timetable) -> Vec<&'static str> {
    codes(&validate_timetable_structure(timetable))
}

fn train() -> Value {
    json!({
        "startSpeedKmh": 0, "maxSpeedKmh": 120, "massTonnes": 200,
        "brakeForceTonnes": 100, "powerKw": 2000,
    })
}

/// `1A01` starts at the yard, calls at Ashfield and Barton, and hands its train
/// to `2B01`, which runs back to Ashfield and leaves the map.
fn two_services() -> Value {
    json!({ "version": 1, "startTime": t("05:00"), "services": [
        {
            "ref": "1A01",
            "description": "Ashfield to Barton",
            "train": train(),
            "actions": [
                { "kind": "startNew", "time": t("05:55"),
                  "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } },
                { "kind": "stop", "location": "Ashfield", "depart": t("06:00") },
                { "kind": "stop", "location": "Barton", "arrive": t("06:10"), "depart": t("06:12") },
                { "kind": "finishNewService", "time": t("06:12"), "nextRef": "2B01" },
            ],
        },
        {
            "ref": "2B01",
            "description": "Barton to the south",
            "actions": [
                { "kind": "startNewService", "time": t("06:12"), "fromRef": "1A01" },
                { "kind": "stop", "location": "Ashfield", "arrive": t("06:20"), "depart": t("06:22") },
                { "kind": "finishExit", "time": t("06:30"), "exits": [{ "gx": 5, "gy": 0 }] },
            ],
        },
    ] })
}
