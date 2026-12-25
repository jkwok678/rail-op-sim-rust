use super::*;

const NONE: [&str; 0] = [];

fn start_new() -> Value {
    json!({ "kind": "startNew", "time": t("06:00"),
        "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } })
}

fn stay() -> Value {
    json!({ "kind": "finishRemainHere" })
}

fn stop(location: &str, times: &[(&str, &str)]) -> Value {
    let mut stop = json!({ "kind": "stop", "location": location });
    for &(name, time) in times {
        stop[name] = json!(t(time));
    }
    stop
}

fn at(kind: &str, time: &str, links: &[(&str, &str)]) -> Value {
    let mut action = json!({ "kind": kind, "time": t(time) });
    for &(name, reference) in links {
        action[name] = json!(reference);
    }
    action
}

fn moved(mut action: Value, time: &str) -> Value {
    action["time"] = json!(t(time));
    action
}

fn of(services: Value) -> Timetable {
    timetable(serde_json::from_value(services).unwrap())
}

fn document(value: Value) -> Timetable {
    serde_json::from_value(value).unwrap()
}

fn one_service(actions: Value) -> Timetable {
    of(json!([{ "ref": "1A01", "train": train(), "actions": actions }]))
}

/// The codes of a one-service timetable with some fields changed.
fn with(changes: Value) -> Vec<&'static str> {
    let mut service = json!({ "ref": "1A01", "train": train(), "actions": [start_new(), stay()] });
    for (name, value) in changes.as_object().unwrap() {
        service[name] = value.clone();
    }
    structure_codes(&of(json!([service])))
}

#[track_caller]
fn assert_reports(timetable: &Timetable, code: &str) {
    let found = structure_codes(timetable);
    assert!(found.contains(&code), "{code} is not in {found:?}");
}

/// Whether an issue with this code names this action of this service.
#[track_caller]
fn assert_reports_at(timetable: &Timetable, code: &str, reference: &str, index: usize) {
    let issues = validate_timetable_structure(timetable);
    assert!(
        issues.iter().any(|i| i.code.as_str() == code
            && i.service_ref.as_deref() == Some(reference)
            && i.action_index == Some(index)),
        "{issues:?}"
    );
}

#[track_caller]
fn assert_service_reports(timetable: &Timetable, reference: &str, code: &str) {
    let issues = validate_timetable_structure(timetable);
    let mut own = issues_for_service(&issues, reference).into_iter();
    assert!(own.any(|i| i.code.as_str() == code), "{issues:?}");
}

fn repeat(interval: i32, increment: i32, count: i32) -> Value {
    json!({ "intervalMinutes": interval, "headcodeIncrement": increment, "count": count })
}

fn new_shuttle(other: &str) -> Value {
    let mut start = start_new();
    start["kind"] = json!("startNewShuttle");
    start["otherRef"] = json!(other);
    start
}

/// An outward shuttle and the return that finishes it, one interval later.
fn linked_shuttle() -> Value {
    json!([
        { "ref": "1A01", "train": train(), "repeat": repeat(30, 1, 2), "actions": [
            new_shuttle("1A02"),
            at("finishNewService", "06:10", &[("nextRef", "1A02")]),
        ] },
        { "ref": "1A02", "repeat": repeat(30, 1, 2), "actions": [
            at("startNewService", "06:10", &[("fromRef", "1A01")]),
            at("finishShuttleRemainHere", "06:30", &[("otherRef", "1A01")]),
        ] },
    ])
}

#[test]
fn accepts_a_hand_over() {
    assert_eq!(validate_timetable_structure(&document(two_services())), []);
}

#[test]
fn accepts_a_split_and_a_join() {
    let split = of(json!([
        { "ref": "1A01", "train": train(), "actions": [
            start_new(), at("frontSplit", "06:10", &[("newRef", "1A02")]), stay(),
        ] },
        { "ref": "1A02", "actions": [
            at("startFromSplit", "06:10", &[("fromRef", "1A01")]), stay(),
        ] },
    ]));
    assert_eq!(structure_codes(&split), NONE);
    let join = of(json!([
        { "ref": "1A01", "train": train(), "actions": [
            start_new(), at("joinedBy", "06:20", &[("otherRef", "1A02")]), stay(),
        ] },
        { "ref": "1A02", "train": train(), "actions": [
            moved(start_new(), "06:05"), at("finishJoin", "06:20", &[("otherRef", "1A01")]),
        ] },
    ]));
    assert_eq!(structure_codes(&join), NONE);
}

#[test]
fn checks_the_timetable_itself() {
    let good = document(two_services());
    let version = Timetable {
        version: 2,
        ..good.clone()
    };
    let issues = validate_timetable_structure(&version);
    assert_eq!(codes(&issues), ["unsupported-version"]);
    assert_eq!(
        issues[0].message,
        "Unsupported timetable version 2 (expected 1)."
    );
    let start_time = Timetable {
        start_time: f64::NAN,
        ..good
    };
    assert_reports(&start_time, "invalid-start-time");
    let service = json!({ "ref": "1A01", "train": train(), "actions": [start_new(), stay()] });
    assert_reports(&of(json!([service, service])), "duplicate-ref");
}

#[test]
fn an_empty_timetable_warns() {
    let issues = validate_timetable_structure(&create_empty_timetable(0.0));
    assert_eq!(codes(&issues), ["no-services"]);
    assert_eq!(issues[0].severity, Severity::Warning);
    assert!(!has_errors(&issues));
}

#[test]
fn checks_a_services_identity() {
    assert_eq!(with(json!({ "ref": "  " })), ["empty-ref"]);
    assert_eq!(with(json!({ "ref": "123456789" })), ["ref-too-long"]);
    // why: JavaScript counts a character outside the basic plane as two.
    assert_eq!(with(json!({ "ref": "🚂🚂🚂🚂" })), NONE);
    assert_eq!(with(json!({ "ref": "🚂🚂🚂🚂1" })), ["ref-too-long"]);
}

#[test]
fn checks_the_shape_of_a_service() {
    let arrive = || stop("Ashfield", &[("arrive", "06:30")]);
    for (actions, expected) in [
        (json!([]), "no-actions"),
        (json!([arrive(), stay()]), "no-start"),
        (json!([start_new(), arrive()]), "no-finish"),
        (
            json!([start_new(), moved(start_new(), "06:05"), stay()]),
            "start-not-first",
        ),
        (
            json!([start_new(), stay(), arrive()]),
            "action-after-finish",
        ),
    ] {
        assert_reports(&one_service(actions), expected);
    }
}

#[test]
fn a_shuttle_needs_a_repeat() {
    let tt = one_service(json!([
        new_shuttle("1A01"),
        at("finishShuttleRemainHere", "06:30", &[("otherRef", "1A01")]),
    ]));
    assert_reports(&tt, "shuttle-needs-repeat");
}

#[test]
fn checks_a_pair_of_shuttles() {
    assert_eq!(structure_codes(&of(linked_shuttle())), NONE);

    let mut late = linked_shuttle();
    late[1]["actions"][1]["time"] = json!(t("06:40"));
    assert_reports(&of(late), "shuttle-time");

    let mut moving = linked_shuttle();
    moving[0]["train"]["startSpeedKmh"] = json!(40);
    assert_reports(&of(moving), "shuttle-start-speed");

    let mut uneven = linked_shuttle();
    uneven[1]["repeat"] = repeat(20, 1, 2);
    assert_reports(&of(uneven), "shuttle-repeat-mismatch");
}

#[test]
fn a_shuttles_feeder_cannot_repeat() {
    let tt = of(json!([
        { "ref": "1A00", "train": train(), "repeat": repeat(10, 1, 1), "actions": [
            start_new(), at("finishToShuttle", "06:10", &[("nextRef", "1A01")]),
        ] },
    ]));
    assert_reports(&tt, "shuttle-no-repeat");
}

#[test]
fn a_shuttles_chain_must_come_back() {
    let tt = of(json!([
        { "ref": "1A01", "train": train(), "repeat": repeat(30, 1, 2), "actions": [
            new_shuttle("1A02"), at("finishNewService", "06:10", &[("nextRef", "1A03")]),
        ] },
        { "ref": "1A03", "actions": [
            at("startNewService", "06:10", &[("fromRef", "1A01")]), stay(),
        ] },
        { "ref": "1A02", "repeat": repeat(30, 1, 2), "actions": [
            start_new(), at("finishShuttleRemainHere", "06:30", &[("otherRef", "1A01")]),
        ] },
    ]));
    assert_reports(&tt, "shuttle-integrity");
}

#[test]
fn finds_one_sided_shuttle_links() {
    let bad_feeder = of(json!([
        { "ref": "1A00", "train": train(), "actions": [start_new(), stay()] },
        { "ref": "1A01", "repeat": repeat(30, 1, 1), "actions": [
            at("startShuttle", "06:00", &[("fromRef", "1A00"), ("otherRef", "1A01")]),
            at("finishShuttleRemainHere", "06:30", &[("otherRef", "1A01")]),
        ] },
    ]));
    assert_service_reports(&bad_feeder, "1A01", "unmatched-reference");
    let bad_tail = of(json!([
        { "ref": "1A01", "train": train(), "repeat": repeat(30, 1, 1), "actions": [
            new_shuttle("1A01"),
            at("finishShuttleRemainHere", "06:30", &[("otherRef", "1A01")]),
        ] },
        { "ref": "1B01", "actions": [
            at("startFromShuttle", "07:00", &[("fromRef", "1A01")]), stay(),
        ] },
    ]));
    assert_service_reports(&bad_tail, "1B01", "unmatched-reference");
}

#[test]
fn a_shuttles_tail_starts_when_the_last_repeat_ends() {
    let tail_at = |time: &str| {
        of(json!([
            { "ref": "1A01", "train": train(), "repeat": repeat(30, 1, 2), "actions": [
                new_shuttle("1A01"),
                at("finishShuttleNewService", "06:30", &[("otherRef", "1A01"), ("nextRef", "1B01")]),
            ] },
            { "ref": "1B01", "actions": [
                at("startFromShuttle", time, &[("fromRef", "1A01")]), stay(),
            ] },
        ]))
    };
    assert_eq!(structure_codes(&tail_at("07:30")), NONE);
    assert_eq!(structure_codes(&tail_at("07:35")), ["shuttle-time"]);
}

#[test]
fn checks_the_train() {
    let missing = of(json!([{ "ref": "1A01", "actions": [start_new(), stay()] }]));
    assert_eq!(structure_codes(&missing), ["missing-train"]);

    let mut unused = two_services();
    unused["services"][1]["train"] = train();
    let issues = validate_timetable_structure(&document(unused));
    assert_eq!(codes(&issues), ["unused-train"]);
    assert!(!has_errors(&issues));

    for (field, value, expected) in [
        ("massTonnes", 0, &["train-spec"][..]),
        ("startSpeedKmh", 200, &["train-spec"]),
        ("powerKw", -1, &["train-spec"]),
        ("powerKw", 0, &[]),
        ("signallerSpeedKmh", 0, &["train-spec"]),
    ] {
        let mut spec = train();
        spec[field] = json!(value);
        assert_eq!(with(json!({ "train": spec })), expected, "{field} {value}");
    }
}

#[test]
fn the_train_of_a_new_service_is_accepted() {
    assert_eq!(with(json!({ "train": create_default_train_spec() })), NONE);
}

#[test]
fn checks_the_times() {
    let early = one_service(json!([moved(start_new(), "04:00"), stay()]));
    assert_reports(&early, "start-before-timetable");

    let backwards = one_service(json!([
        start_new(),
        stop("Ashfield", &[("depart", "06:10")]),
        stop("Barton", &[("arrive", "06:05")]),
        stay(),
    ]));
    assert_reports_at(&backwards, "time-goes-backwards", "1A01", 2);

    let mut dwell = stop("Ashfield", &[("arrive", "06:05")]);
    dwell["minDwellSeconds"] = json!(-30);
    for (stop, expected) in [
        (
            stop("Ashfield", &[("arrive", "06:10"), ("depart", "06:05")]),
            "depart-before-arrive",
        ),
        (stop("Ashfield", &[]), "stop-without-time"),
        (dwell, "invalid-dwell"),
    ] {
        assert_reports(&one_service(json!([start_new(), stop, stay()])), expected);
    }

    let mut not_a_time = one_service(json!([start_new(), stay()]));
    let turn = Action::ChangeDirection(ChangeDirection {
        warning: None,
        time: f64::NAN,
    });
    not_a_time.services[0].actions.insert(1, turn);
    assert_reports(&not_a_time, "invalid-time");
}

#[test]
fn a_split_takes_some_of_the_mass_and_any_of_the_power() {
    let splitting = |mass_percent, power_percent| {
        let mut tt = one_service(json!([start_new(), stay()]));
        let split = Action::RearSplit(Split {
            warning: None,
            time: t("06:10"),
            new_ref: "1A02".to_owned(),
            mass_percent,
            power_percent,
        });
        tt.services[0].actions.insert(1, split);
        let found = structure_codes(&tt);
        found.into_iter().filter(|c| *c == "split-shares").count()
    };
    assert_eq!(splitting(None, None), 0);
    assert_eq!(splitting(Some(1.0), Some(0.0)), 0);
    assert_eq!(splitting(Some(99.0), Some(100.0)), 0);
    assert_eq!(splitting(Some(0.0), None), 1);
    assert_eq!(splitting(Some(100.0), None), 1);
    assert_eq!(splitting(None, Some(-1.0)), 1);
    assert_eq!(splitting(Some(f64::NAN), Some(101.0)), 2);
}

#[test]
fn a_train_stops_before_it_joins_another() {
    let join = || at("finishJoin", "06:10", &[("otherRef", "1B01")]);
    let pass = || at("pass", "06:05", &[("location", "Ashfield")]);
    let arrive = || stop("Barton", &[("arrive", "06:08")]);
    let turn = || at("changeDirection", "06:09", &[]);
    let joins = |actions: Value, start_speed: i32| {
        let mut tt = one_service(actions);
        tt.services[0].train.as_mut().unwrap().start_speed_kmh = f64::from(start_speed);
        structure_codes(&tt).contains(&"join-needs-stop")
    };
    assert!(joins(json!([start_new(), pass(), join()]), 0));
    assert!(joins(json!([start_new(), join()]), 40));
    assert!(!joins(json!([start_new(), pass(), arrive(), join()]), 0));
    assert!(!joins(json!([start_new(), arrive(), turn(), join()]), 40));
    assert!(!joins(json!([start_new(), join()]), 0));

    let passing = one_service(json!([start_new(), pass(), join()]));
    assert_reports_at(&passing, "join-needs-stop", "1A01", 2);
}

#[test]
fn some_finishes_cannot_carry_a_warning() {
    let warned = |mut last: Value, warning: bool| {
        last["warning"] = json!(warning);
        structure_codes(&one_service(json!([start_new(), last]))).contains(&"warning-not-allowed")
    };
    let join = || at("finishJoin", "06:10", &[("otherRef", "1B01")]);
    assert!(warned(join(), true));
    assert!(warned(stay(), true));
    assert!(!warned(join(), false));
    let hand_over = at("finishNewService", "06:10", &[("nextRef", "1B01")]);
    assert!(!warned(hand_over, true));
}

#[test]
fn reads_a_lone_time_at_the_first_place_as_leaving_and_runs_past_midnight() {
    for [start, leave, arrive] in [["05:58", "06:00", "06:05"], ["23:45", "23:50", "25:10"]] {
        let tt = one_service(json!([
            moved(start_new(), start),
            stop("Ashfield", &[("depart", leave)]),
            stop("Barton", &[("arrive", arrive)]),
            stay(),
        ]));
        assert_eq!(structure_codes(&tt), NONE);
    }
}

#[test]
fn checks_a_repeat() {
    let repeating = |reference: &str, repeat| with(json!({ "ref": reference, "repeat": repeat }));
    assert_eq!(repeating("1A01", repeat(30, 2, 4)), NONE);
    assert_eq!(repeating("1A01", repeat(0, 1, 2)), ["repeat-interval"]);
    assert_eq!(repeating("1A01", repeat(30, 1, 0)), ["repeat-count"]);
    assert_eq!(repeating("1A01", repeat(30, -1, 2)), ["repeat-increment"]);
    for reference in ["1A0X", "1AX1", "1"] {
        assert_eq!(repeating(reference, repeat(30, 1, 2)), ["repeat-headcode"]);
        assert_eq!(repeating(reference, repeat(30, 0, 2)), NONE);
    }
}

#[test]
fn a_link_names_another_service_that_is_there() {
    let mut tt = document(two_services());
    tt.services.pop();
    let issues = validate_timetable_structure(&tt);
    assert_eq!(codes(&issues), ["unknown-service-ref"]);
    assert_eq!(issues[0].service_ref.as_deref(), Some("1A01"));

    let itself = one_service(json!([
        start_new(),
        at("finishNewService", "06:30", &[("nextRef", "1A01")]),
    ]));
    assert_reports(&itself, "self-reference");
}

#[test]
fn both_ends_of_a_link_name_each_other_at_one_time() {
    let mut not_taken_up = two_services();
    not_taken_up["services"][1]["actions"][0] = moved(start_new(), "06:12");
    not_taken_up["services"][1]["train"] = train();
    assert_eq!(
        structure_codes(&document(not_taken_up)),
        ["unmatched-reference"]
    );

    let mut not_handed_over = two_services();
    not_handed_over["services"][0]["actions"][3] = stay();
    let issues = validate_timetable_structure(&document(not_handed_over));
    assert_eq!(codes(&issues), ["unmatched-reference"]);
    assert_eq!(issues_for_service(&issues, "2B01").len(), 1);

    let mut late = two_services();
    late["services"][1]["actions"][0]["time"] = json!(t("06:15"));
    assert_reports(&document(late), "reference-time-mismatch");
}

#[test]
fn linked_services_repeat_alike() {
    let repeating = |first: Option<Value>, second: Option<Value>| {
        let mut tt = two_services();
        for (i, repeat) in [first, second].into_iter().enumerate() {
            if let Some(repeat) = repeat {
                tt["services"][i]["repeat"] = repeat;
            }
        }
        structure_codes(&document(tt))
    };
    let usual = || Some(repeat(30, 2, 4));
    assert_eq!(repeating(usual(), usual()), NONE);
    for (first, second) in [
        (usual(), None),
        (None, usual()),
        (usual(), Some(repeat(60, 2, 4))),
        (usual(), Some(repeat(30, 1, 4))),
        (usual(), Some(repeat(30, 2, 2))),
    ] {
        assert_eq!(repeating(first, second), ["repeat-mismatch"]);
    }
}

#[test]
fn a_service_cannot_start_from_the_same_split_twice() {
    let from_split = at("startFromSplit", "06:10", &[("fromRef", "1A01")]);
    let tt = of(json!([
        { "ref": "1A01", "train": train(), "actions": [
            start_new(), at("frontSplit", "06:10", &[("newRef", "1A02")]), stay(),
        ] },
        { "ref": "1A02", "actions": [from_split, from_split, stay()] },
    ]));
    assert_reports(&tt, "ambiguous-reference");
}

#[test]
fn issues_are_picked_out_by_service() {
    let mut tt = two_services();
    tt["services"][0]["train"]["powerKw"] = json!(-1);
    let issues = validate_timetable_structure(&document(tt));
    assert!(issues_for_service(&issues, "2B01").is_empty());
    let own = issues_for_service(&issues, "1A01");
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].code, IssueCode::TrainSpec);
}

/// A feeder, the shuttle it forms and the service that shuttle ends as, all matched.
fn shuttle_with_feeder_and_tail() -> Timetable {
    of(json!([
        { "ref": "1A00", "train": train(), "actions": [
            start_new(), at("finishToShuttle", "06:10", &[("nextRef", "1A01")]),
        ] },
        { "ref": "1A01", "repeat": repeat(30, 1, 1), "actions": [
            at("startShuttle", "06:10", &[("fromRef", "1A00"), ("otherRef", "1A01")]),
            at("finishShuttleNewService", "06:40", &[("otherRef", "1A01"), ("nextRef", "1B01")]),
        ] },
        { "ref": "1B01", "actions": [
            at("startFromShuttle", "07:10", &[("fromRef", "1A01")]), stay(),
        ] },
    ]))
}

/// The same with one service's actions swapped, and the services that name it unchanged.
fn with_actions(reference: &str, list: Value) -> Timetable {
    let mut tt = shuttle_with_feeder_and_tail();
    let mut services = tt.services.iter_mut();
    services.find(|s| s.reference == reference).unwrap().actions = actions(list);
    tt
}

#[test]
fn accepts_a_feeder_shuttle_and_tail_that_match() {
    assert_eq!(structure_codes(&shuttle_with_feeder_and_tail()), NONE);
}

#[test]
fn checks_a_shuttles_feeder() {
    let other_start = with_actions("1A01", json!([start_new(), stay()]));
    assert_service_reports(&other_start, "1A00", "unmatched-reference");
    for (time, next, code) in [
        ("06:05", "1A01", "shuttle-time"),
        ("06:10", "9Z99", "unknown-service-ref"),
        ("06:10", "1A00", "self-reference"),
    ] {
        let hand_over = at("finishToShuttle", time, &[("nextRef", next)]);
        let tt = with_actions("1A00", json!([start_new(), hand_over]));
        assert_reports_at(&tt, code, "1A00", 1);
    }
}

#[test]
fn checks_a_shuttles_tail() {
    let other_start = with_actions("1B01", json!([start_new(), stay()]));
    assert_service_reports(&other_start, "1A01", "unmatched-reference");
    for (service, from, code) in [
        ("1B01", "9Z99", "unknown-service-ref"),
        ("1A00", "1A00", "self-reference"),
    ] {
        let take_over = at("startFromShuttle", "07:10", &[("fromRef", from)]);
        let tt = with_actions(service, json!([take_over, stay()]));
        assert_reports_at(&tt, code, service, 0);
    }
}

#[test]
fn a_shuttle_goes_back_to_the_service_it_alternates_with() {
    for (other, code) in [
        ("1A00", "unmatched-reference"),
        ("9Z99", "unknown-service-ref"),
    ] {
        let back = at("finishShuttleRemainHere", "07:30", &[("otherRef", other)]);
        let mut tt = with_actions("1B01", json!([start_new(), back]));
        tt.services[2].repeat = tt.services[1].repeat;
        assert_reports_at(&tt, code, "1B01", 1);
    }
}

#[test]
fn a_shuttle_repeats_at_least_once() {
    let mut tt = shuttle_with_feeder_and_tail();
    tt.services[1].repeat.as_mut().unwrap().count = 0;
    let issues = validate_timetable_structure(&tt);
    assert!(issues.iter().any(|i| {
        i.code == IssueCode::ShuttleNeedsRepeat
            && i.message == "\"1A01\" must run at least one repeat."
    }));
}

#[test]
fn a_well_formed_file_can_still_be_judged() {
    let parsed = parse_timetable(json!({ "version": 1, "startTime": t("05:00"), "services": [
        { "ref": "1A01", "actions": [stop("Ashfield", &[("arrive", "06:00")])] },
    ] }))
    .unwrap();
    assert_eq!(structure_codes(&parsed), ["no-start", "no-finish"]);
}

#[test]
fn an_issue_is_written_as_the_web_app_writes_it() {
    let issues = validate_timetable_structure(&one_service(json!([stay()])));
    assert_eq!(
        serde_json::to_string(&issues[0]).unwrap(),
        "{\"severity\":\"error\",\"code\":\"no-start\",\"message\":\"\\\"1A01\\\" must begin with a \
         start action (startNew, startFromSplit, startNewService, startNewShuttle, startShuttle, \
         startFromShuttle).\",\"serviceRef\":\"1A01\",\"actionIndex\":0}"
    );
}
