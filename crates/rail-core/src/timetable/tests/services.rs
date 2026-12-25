use super::*;

fn every_kind(time: f64) -> Vec<Action> {
    let cell = json!({ "gx": 0, "gy": 0 });
    ActionKind::ALL
        .iter()
        .map(|kind| {
            action(json!({
                "kind": kind, "time": time, "rear": cell, "front": cell, "exits": [cell],
                "location": "Ashfield", "arrive": time, "depart": time + 90.0,
                "minDwellSeconds": 30, "description": "x", "maxSpeedKmh": 60,
                "fromRef": "9Z99", "newRef": "3C01", "nextRef": "3C01", "otherRef": "2B01",
            }))
        })
        .collect()
}

fn of(actions: Vec<Action>) -> Service {
    let repeat = json!({ "intervalMinutes": 30, "headcodeIncrement": 1, "count": 2 });
    Service {
        actions,
        ..service(json!({ "ref": "1A01", "actions": [], "repeat": repeat }))
    }
}

fn passes(times: &[&str]) -> Service {
    let pass =
        |time: &&str| action(json!({ "kind": "pass", "time": t(time), "location": "Barton" }));
    of(times.iter().map(pass).collect())
}

#[test]
fn every_kind_of_action_is_a_start_a_finish_or_between() {
    for a in every_kind(60.0) {
        let groups = [
            is_start_action(&a),
            is_intermediate_action(&a),
            is_finish_action(&a),
        ];
        assert_eq!(groups.iter().filter(|&&g| g).count(), 1, "{a:?}");
        let written = serde_json::to_value(&a).unwrap();
        assert_eq!(written["kind"], a.kind().as_str());
        let time = written
            .get("time")
            .or(written.get("arrive"))
            .and_then(Value::as_f64);
        assert_eq!(action_time(&a), time);
    }
}

#[test]
fn moves_the_times_of_every_kind_of_action_and_nothing_else() {
    let before = of(every_kind(t("06:00:30")));
    let later = shift_service(&before, 420.0).unwrap();
    assert_eq!(later, of(every_kind(t("06:07:30"))));
    assert_eq!(shift_service(&later, -420.0).unwrap(), before);
}

#[test]
fn leaves_a_stops_missing_time_missing() {
    let lone = |time| {
        of(actions(
            json!([{ "kind": "stop", "location": "Ashfield", "depart": t(time) }]),
        ))
    };
    assert_eq!(shift_service(&lone("06:00"), 60.0), Ok(lone("06:01")));
}

#[test]
fn moves_a_service_only_while_all_its_times_stay_in_range() {
    let early = passes(&["00:10", "00:05"]);
    assert_eq!(
        shift_service(&early, -300.0),
        Ok(passes(&["00:05", "00:00"]))
    );
    assert_eq!(
        shift_service(&early, -360.0),
        Err(OutOfRange { time: t("00:05") })
    );
    let late = passes(&["95:00", "95:58:59"]);
    assert_eq!(
        shift_service(&late, 60.0),
        Ok(passes(&["95:01", "95:59:59"]))
    );
    assert_eq!(
        shift_service(&late, 120.0),
        Err(OutOfRange {
            time: t("95:58:59")
        })
    );
    let stop = of(actions(json!([
        { "kind": "stop", "location": "Ashfield", "arrive": t("95:50"), "depart": t("95:55") }
    ])));
    assert_eq!(
        shift_service(&stop, 300.0),
        Err(OutOfRange { time: t("95:55") })
    );
}

fn read(list: Value) -> Value {
    let times = read_stop_times(&of(actions(list)), None);
    json!(
        times
            .iter()
            .map(|t| t.map(|t| [t.arrive, t.depart]))
            .collect::<Vec<_>>()
    )
}

fn enter() -> Value {
    json!({ "kind": "startNew", "time": 0, "rear": { "gx": 1, "gy": 0 }, "front": { "gx": 2, "gy": 0 } })
}

fn arriving(location: &str, arrive: i32) -> Value {
    json!({ "kind": "stop", "location": location, "arrive": arrive })
}

#[test]
fn reads_a_second_lone_time_at_one_place_as_leaving_it() {
    assert_eq!(
        read(json!([
            enter(),
            { "kind": "stop", "location": "Alpha", "depart": 60 },
            { "kind": "changeDirection", "time": 120 },
            arriving("Alpha", 180),
            arriving("Beta", 240),
            { "kind": "finishRemainHere" },
        ])),
        json!([null, [60.0, null], null, [null, 180.0], [240.0, null], null])
    );
}

#[test]
fn reads_the_first_lone_time_of_a_standing_train_as_leaving() {
    assert_eq!(
        read(
            json!([{ "kind": "startNewService", "time": 0, "fromRef": "1A00" }, arriving("Alpha", 60)])
        ),
        json!([null, [null, 60.0]])
    );
    assert_eq!(
        read(json!([
            enter(),
            arriving("Alpha", 60),
            arriving("Beta", 120)
        ])),
        json!([null, [null, 60.0], [120.0, null]])
    );
}

#[test]
fn reads_lone_times_at_different_places_as_arrivals_once_under_way() {
    assert_eq!(
        read(json!([
            enter(),
            { "kind": "pass", "location": "Junction", "time": 30 },
            arriving("Alpha", 60),
            arriving("Beta", 120),
        ])),
        json!([null, null, [60.0, null], [120.0, null]])
    );
}

#[test]
fn keeps_both_times_of_a_stop_and_forgets_the_place_once_the_train_leaves() {
    assert_eq!(
        read(json!([
            enter(),
            { "kind": "stop", "location": "Alpha", "arrive": 60, "depart": 90 },
            arriving("Alpha", 180),
            { "kind": "pass", "location": "Beta", "time": 200 },
            arriving("Alpha", 240),
        ])),
        json!([null, [60.0, 90.0], [180.0, null], null, [240.0, null]])
    );
}

fn reversed(list: Value) -> Vec<Action> {
    reverse_service(&of(actions(list))).actions
}

fn enters(time: &str) -> Value {
    let mut start = enter();
    start["time"] = json!(t(time));
    start
}

fn leaves(time: &str) -> Value {
    json!({ "kind": "finishExit", "time": t(time), "exits": [{ "gx": 0, "gy": 0 }] })
}

fn takes_over() -> Value {
    json!({ "kind": "startNewService", "time": 0, "fromRef": "" })
}

fn hands_over(time: &str) -> Value {
    json!({ "kind": "finishNewService", "time": t(time), "nextRef": "" })
}

#[test]
fn mirrors_every_time_from_the_last_swapping_arrivals_and_departures() {
    assert_eq!(
        reversed(json!([
            enters("06:00"),
            { "kind": "stop", "location": "Ashfield", "depart": t("06:02") },
            { "kind": "pass", "time": t("06:10"), "location": "Junction" },
            { "kind": "stop", "location": "Barton", "arrive": t("06:20"), "depart": t("06:23") },
            leaves("06:30"),
        ])),
        actions(json!([
            takes_over(),
            { "kind": "stop", "location": "Barton", "arrive": t("00:07"), "depart": t("00:10") },
            { "kind": "pass", "time": t("00:20"), "location": "Junction" },
            { "kind": "stop", "location": "Ashfield", "arrive": t("00:28") },
            hands_over("00:30"),
        ]))
    );
}

#[test]
fn keeps_both_halves_of_a_stop_around_a_change_of_direction() {
    assert_eq!(
        reversed(json!([
            enters("06:00"),
            { "kind": "stop", "location": "Ashfield", "arrive": t("06:10") },
            { "kind": "changeDirection", "time": t("06:12") },
            { "kind": "stop", "location": "Ashfield", "arrive": t("06:15") },
            leaves("06:30"),
        ])),
        actions(json!([
            takes_over(),
            { "kind": "stop", "location": "Ashfield", "arrive": t("00:15") },
            { "kind": "changeDirection", "time": t("00:18") },
            { "kind": "stop", "location": "Ashfield", "depart": t("00:20") },
            hands_over("00:30"),
        ]))
    );
}

#[test]
fn mirrors_from_the_last_booked_time_when_the_train_remains_there() {
    for (last, first, finish) in [
        (
            json!({ "arrive": t("06:20") }),
            json!({ "depart": 0 }),
            "00:20",
        ),
        (
            json!({ "arrive": t("06:20"), "depart": t("06:25") }),
            json!({ "arrive": 0, "depart": t("00:05") }),
            "00:25",
        ),
    ] {
        let at_barton = |mut stop: Value| {
            stop["kind"] = json!("stop");
            stop["location"] = json!("Barton");
            stop
        };
        let back = reversed(json!([
            enters("06:00"),
            { "kind": "stop", "location": "Ashfield", "depart": t("06:05") },
            at_barton(last),
            { "kind": "finishRemainHere" },
        ]));
        assert_eq!(back[0], action(takes_over()));
        assert_eq!(back[1], action(at_barton(first)));
        assert_eq!(back.last(), Some(&action(hands_over(finish))));
    }
}

#[test]
fn keeps_what_each_action_does_but_not_its_link_warning_or_dwell() {
    let time = t("06:10");
    let mirrored = t("00:10");
    assert_eq!(
        reversed(json!([
            enters("06:00"),
            { "kind": "stop", "location": "Ashfield", "arrive": time, "depart": time,
              "minDwellSeconds": 30, "warning": true },
            { "kind": "frontSplit", "time": time, "newRef": "2B01", "massPercent": 30 },
            { "kind": "rearSplit", "time": time, "newRef": "2B02", "powerPercent": 0 },
            { "kind": "joinedBy", "time": time, "otherRef": "2B03", "warning": true },
            { "kind": "changeDescription", "time": time, "description": "Express" },
            { "kind": "changeMaxSpeed", "time": time, "maxSpeedKmh": 60 },
            leaves("06:20"),
        ])),
        actions(json!([
            takes_over(),
            { "kind": "changeMaxSpeed", "time": mirrored, "maxSpeedKmh": 60 },
            { "kind": "changeDescription", "time": mirrored, "description": "Express" },
            { "kind": "joinedBy", "time": mirrored, "otherRef": "" },
            { "kind": "rearSplit", "time": mirrored, "newRef": "", "powerPercent": 0 },
            { "kind": "frontSplit", "time": mirrored, "newRef": "", "massPercent": 30 },
            { "kind": "stop", "location": "Ashfield", "arrive": mirrored, "depart": mirrored },
            hands_over("00:20"),
        ]))
    );
}

#[test]
fn keeps_the_train_and_leaves_out_the_description_and_repeat() {
    let outward = service(json!({
        "ref": "1A01", "description": "Ashfield to Barton", "train": train(),
        "repeat": { "intervalMinutes": 30, "headcodeIncrement": 1, "count": 2 },
        "actions": [enters("06:00"), leaves("06:20")],
    }));
    assert_eq!(
        reverse_service(&outward),
        service(json!({ "ref": "1A01", "train": train(),
            "actions": [takes_over(), hands_over("00:20")] }))
    );
}

#[test]
fn a_reversed_service_has_only_its_links_left_to_fill_in() {
    let outward = service(json!({ "ref": "1A01", "train": train(), "actions": [
        enters("06:00"),
        { "kind": "stop", "location": "Ashfield", "arrive": t("06:05"), "depart": t("06:07") },
        leaves("06:20"),
    ] }));
    let issues = validate_timetable_structure(&timetable(vec![reverse_service(&outward)]));
    let found: Vec<_> = issues
        .iter()
        .map(|i| (i.severity, i.code, i.action_index))
        .collect();
    assert_eq!(
        found,
        [
            (Severity::Warning, IssueCode::UnusedTrain, None),
            (Severity::Error, IssueCode::UnknownServiceRef, Some(2)),
            (Severity::Error, IssueCode::UnknownServiceRef, Some(0)),
        ]
    );
}

#[test]
fn reversing_twice_gives_back_every_time_and_place() {
    let outward = service(json!({ "ref": "1A01", "actions": [
        takes_over(),
        { "kind": "changeDirection", "time": t("00:01") },
        { "kind": "stop", "location": "Ashfield", "depart": t("00:02") },
        { "kind": "pass", "time": t("00:10"), "location": "Junction" },
        { "kind": "stop", "location": "Barton", "arrive": t("00:20") },
        { "kind": "changeDirection", "time": t("00:21") },
        { "kind": "stop", "location": "Barton", "depart": t("00:23") },
        { "kind": "stop", "location": "Carlow", "arrive": t("00:30"), "depart": t("00:31") },
        { "kind": "stop", "location": "Denby", "arrive": t("00:40") },
        hands_over("00:42"),
    ] }));
    assert_eq!(reverse_service(&reverse_service(&outward)), outward);
}
