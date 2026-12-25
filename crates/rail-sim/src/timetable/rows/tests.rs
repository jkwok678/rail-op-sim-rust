use rail_core::timetable::Action;
use serde_json::{Value, json};

use super::{action_row, timetable_step_state};
use crate::fixtures::t;
use crate::types::{TrainStatus, TrainTimetableState};

fn row(action: Value) -> Value {
    let action: Action = serde_json::from_value(action).unwrap();
    serde_json::to_value(action_row(&action, 0.0)).unwrap()
}

#[test]
fn passed_steps_are_done_and_the_current_step_is_next() {
    let state = |i| timetable_step_state(i, 1, false, TrainStatus::Running);
    assert_eq!(state(0), TrainTimetableState::Done);
    assert_eq!(state(1), TrainTimetableState::Next);
    assert_eq!(state(2), TrainTimetableState::Upcoming);
}

#[test]
fn there_is_no_next_step_once_crashed() {
    let state = timetable_step_state(1, 1, false, TrainStatus::Crashed);
    assert_eq!(state, TrainTimetableState::Upcoming);
}

#[test]
fn every_step_is_finished_when_the_working_is_done_and_the_train_finished() {
    let state = |status| timetable_step_state(2, 1, true, status);
    assert_eq!(state(TrainStatus::Finished), TrainTimetableState::Done);
    assert_eq!(state(TrainStatus::Running), TrainTimetableState::Upcoming);
}

#[test]
fn a_stop_shows_its_booked_times_or_the_one_it_has() {
    let both =
        json!({"kind": "stop", "location": "Ashfield", "arrive": t("07:00"), "depart": t("07:02")});
    assert_eq!(
        row(both),
        json!({
            "time": "07:00–07:02",
            "label": "Ashfield",
            "split": {
                "arrival": {"time": "07:00", "label": "arr Ashfield"},
                "departure": {"time": "07:02", "label": "dep Ashfield"},
            },
        })
    );
    let arrival = json!({"kind": "stop", "location": "Ashfield", "arrive": t("07:10")});
    assert_eq!(
        row(arrival),
        json!({"time": "07:10", "label": "arr Ashfield"})
    );
    let departure = json!({"kind": "stop", "location": "Ashfield", "depart": t("07:20")});
    assert_eq!(
        row(departure),
        json!({"time": "07:20", "label": "dep Ashfield"})
    );
    let untimed = json!({"kind": "stop", "location": "Ashfield"});
    assert_eq!(row(untimed), json!({"time": null, "label": "Ashfield"}));
    let pass = json!({"kind": "pass", "location": "Ashfield", "time": t("07:30")});
    assert_eq!(
        row(pass),
        json!({"time": "07:30", "label": "pass Ashfield"})
    );
}

#[test]
fn each_other_kind_is_described() {
    let cases = [
        (json!({"kind": "changeDirection"}), "reverse"),
        (
            json!({"kind": "changeDescription", "description": "Empty"}),
            "rename \"Empty\"",
        ),
        (
            json!({"kind": "changeMaxSpeed", "maxSpeedKmh": 45}),
            "max 45 km/h",
        ),
        (
            json!({"kind": "frontSplit", "newRef": "2B01"}),
            "split → 2B01",
        ),
        (
            json!({"kind": "rearSplit", "newRef": "2B01"}),
            "split → 2B01",
        ),
        (
            json!({"kind": "joinedBy", "otherRef": "2B01"}),
            "joined by 2B01",
        ),
        (
            json!({"kind": "finishJoin", "otherRef": "2B01"}),
            "join 2B01",
        ),
        (
            json!({"kind": "finishNewService", "nextRef": "2B01"}),
            "→ 2B01",
        ),
        (
            json!({"kind": "finishToShuttle", "nextRef": "2B01"}),
            "→ shuttle 2B01",
        ),
        (
            json!({"kind": "finishShuttleRemainHere", "otherRef": "2B01"}),
            "shuttle ↔ 2B01",
        ),
        (
            json!({"kind": "finishShuttleNewService", "otherRef": "2B01", "nextRef": "2C01"}),
            "shuttle ↔ 2B01 → 2C01",
        ),
    ];
    for (mut action, label) in cases {
        action["time"] = json!(t("07:00"));
        assert_eq!(row(action), json!({"time": "07:00", "label": label}));
    }
}
