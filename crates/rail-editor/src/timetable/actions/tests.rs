use rail_core::timetable::parse_sim_time;

use super::*;

fn t() -> SimTime {
    parse_sim_time("07:15").unwrap()
}

fn at(time: SimTime, other_ref: &str) -> ActionSeed<'_> {
    ActionSeed {
        time: Some(time),
        other_ref,
        ..ActionSeed::default()
    }
}

fn parsed(value: serde_json::Value) -> Action {
    serde_json::from_value(value).unwrap()
}

#[test]
fn lists_every_action_kind() {
    for kind in ActionKind::ALL {
        let listed = ACTION_KIND_OPTIONS.iter().filter(|o| o.kind == *kind);
        assert_eq!(listed.count(), 1, "{kind}");
    }
    assert_eq!(ActionKind::ALL.len(), ACTION_KIND_OPTIONS.len());
}

#[test]
fn builds_and_describes_every_kind() {
    for &kind in ActionKind::ALL {
        let action = create_action(kind, at(t(), ""));
        assert_eq!(action.kind(), kind);
        assert!(!describe_action(&action).is_empty());
    }
}

#[test]
fn places_a_new_train_facing_along_the_row() {
    let seed = ActionSeed {
        cell: Some(Cell { gx: 3, gy: 4 }),
        ..at(t(), "")
    };
    assert_eq!(
        create_action(ActionKind::StartNew, seed),
        parsed(serde_json::json!({ "kind": "startNew", "time": t(),
            "rear": { "gx": 3, "gy": 4 }, "front": { "gx": 4, "gy": 4 } }))
    );
}

#[test]
fn seeds_a_stop_from_the_one_time_and_gives_remain_here_none() {
    let seed = ActionSeed {
        location: "Ashfield",
        ..at(t(), "")
    };
    assert_eq!(
        create_action(ActionKind::Stop, seed),
        parsed(
            serde_json::json!({ "kind": "stop", "location": "Ashfield", "arrive": t(), "depart": t() })
        )
    );
    assert_eq!(
        create_action(ActionKind::FinishRemainHere, ActionSeed::default()),
        parsed(serde_json::json!({ "kind": "finishRemainHere" }))
    );
}

#[test]
fn carries_the_other_service_into_whichever_field_names_it() {
    let made = |kind| serde_json::to_value(create_action(kind, at(t(), "2B01"))).unwrap();
    assert_eq!(made(ActionKind::StartNewService)["fromRef"], "2B01");
    assert_eq!(made(ActionKind::RearSplit)["newRef"], "2B01");
    assert_eq!(made(ActionKind::JoinedBy)["otherRef"], "2B01");
    assert_eq!(made(ActionKind::FinishNewService)["nextRef"], "2B01");
}

#[test]
fn describes_actions_as_the_rows_read() {
    let line = |value| describe_action(&parsed(value));
    assert_eq!(
        line(serde_json::json!({ "kind": "stop", "location": "Barton",
            "arrive": 25_200.0, "depart": 25_320.0 })),
        "07:00\u{2013}07:02 Barton"
    );
    assert_eq!(
        line(serde_json::json!({ "kind": "stop", "location": "", "depart": t() })),
        "07:15 (nowhere)"
    );
    assert_eq!(
        line(serde_json::json!({ "kind": "finishExit", "time": t(),
            "exits": [{ "gx": 0, "gy": 1 }, { "gx": 9, "gy": 1 }] })),
        "07:15 exit (0, 1) or (9, 1)"
    );
    assert_eq!(
        describe_action(&create_action(ActionKind::StartShuttle, at(t(), "2B01"))),
        "07:15 shuttle from 2B01 \u{2194} 2B01"
    );
    assert_eq!(
        describe_action(&create_action(
            ActionKind::FinishShuttleRemainHere,
            at(t(), "2B01")
        )),
        "07:15 shuttle \u{2194} 2B01"
    );
}

#[test]
fn changing_the_kind_keeps_what_the_new_one_has_a_place_for() {
    let cases = [
        (
            serde_json::json!({ "kind": "startNew", "time": 60.0, "warning": true,
                "rear": { "gx": 4, "gy": 2 }, "front": { "gx": 5, "gy": 2 } }),
            serde_json::json!({ "kind": "startNewShuttle", "time": 60.0, "warning": true,
                "rear": { "gx": 4, "gy": 2 }, "front": { "gx": 5, "gy": 2 }, "otherRef": "" }),
        ),
        (
            serde_json::json!({ "kind": "startNewService", "time": 60.0, "fromRef": "1A01" }),
            serde_json::json!({ "kind": "startFromSplit", "time": 60.0, "fromRef": "1A01" }),
        ),
        (
            serde_json::json!({ "kind": "finishShuttleNewService", "time": 60.0,
                "nextRef": "5T00", "otherRef": "2B50" }),
            serde_json::json!({ "kind": "finishShuttleRemainHere", "time": 60.0, "otherRef": "2B50" }),
        ),
        (
            serde_json::json!({ "kind": "finishJoin", "time": 60.0, "otherRef": "1A01" }),
            serde_json::json!({ "kind": "finishShuttleRemainHere", "time": 60.0, "otherRef": "" }),
        ),
        (
            serde_json::json!({ "kind": "finishNewService", "time": 60.0, "nextRef": "1A01",
                "warning": true }),
            serde_json::json!({ "kind": "finishRemainHere" }),
        ),
    ];
    for (from, to) in cases {
        let to = parsed(to);
        assert_eq!(change_action_kind(&parsed(from), to.kind(), None), to);
    }
}

#[test]
fn a_finish_after_remain_here_takes_the_time_before_it() {
    let stay = create_action(ActionKind::FinishRemainHere, ActionSeed::default());
    let changed = change_action_kind(&stay, ActionKind::FinishExit, Some(90.0));
    assert_eq!(action_time(&changed), Some(90.0));
}
