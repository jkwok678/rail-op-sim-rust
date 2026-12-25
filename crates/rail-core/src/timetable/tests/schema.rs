use super::*;

fn problem(input: Value) -> String {
    parse_timetable(input).unwrap_err().to_string()
}

fn with_service(service: Value) -> Value {
    json!({ "version": 1, "startTime": 0, "services": [service] })
}

fn with_action(action: Value) -> Value {
    with_service(json!({ "ref": "1A01", "actions": [action] }))
}

#[test]
fn an_empty_timetable() {
    let empty = create_empty_timetable(t("05:00"));
    assert_eq!(
        serde_json::to_value(&empty).unwrap(),
        json!({ "version": SERIALIZED_TIMETABLE_VERSION, "startTime": 18_000.0, "services": [] })
    );
}

#[test]
fn returns_a_timetable_unchanged() {
    let full = json!({
        "version": 1,
        "title": "Weekday service",
        "startTime": 18_000.0,
        "services": [{
            "ref": "1A01",
            "description": "The early one",
            "train": {
                "startSpeedKmh": 0.0, "maxSpeedKmh": 120.0, "massTonnes": 200.0,
                "brakeForceTonnes": 100.0, "powerKw": 2000.0, "signallerSpeedKmh": 40.0,
            },
            "repeat": { "intervalMinutes": 30.0, "headcodeIncrement": 2, "count": 3 },
            "actions": [
                { "kind": "startNew", "warning": true, "time": 21_600.0,
                  "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 },
                  "signallerControl": true },
                { "kind": "stop", "location": "Ashfield", "arrive": 21_900.0,
                  "depart": 22_020.0, "minDwellSeconds": 60.0 },
                { "kind": "changeDirection", "warning": false, "time": 22_080.0 },
                { "kind": "frontSplit", "time": 22_100.0, "newRef": "1A02", "massPercent": 30.0 },
                { "kind": "rearSplit", "time": 22_100.0, "newRef": "1A03", "powerPercent": 0.0 },
                { "kind": "changeDescription", "time": 22_140.0, "description": "now the late one" },
                { "kind": "changeMaxSpeed", "time": 22_200.0, "maxSpeedKmh": 60.0 },
                { "kind": "pass", "time": 22_260.0, "location": "Barton" },
                { "kind": "finishExit", "time": 23_400.0,
                  "exits": [{ "gx": 5, "gy": 0 }, { "gx": -1, "gy": 0 }] },
            ],
        }],
    });
    let parsed = parse_timetable(full.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), full);

    let shuttle = json!({ "version": 1, "startTime": 0.0, "services": [
        { "ref": "1A01", "actions": [
            { "kind": "finishToShuttle", "time": 300.0, "nextRef": "1A02" },
            { "kind": "finishRemainHere" },
        ] },
        { "ref": "1A02", "actions": [
            { "kind": "startShuttle", "time": 300.0, "fromRef": "1A01", "otherRef": "1A02" },
            { "kind": "finishShuttleRemainHere", "time": 600.0, "otherRef": "1A02" },
        ] },
    ] });
    let parsed = parse_timetable(shuttle.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), shuttle);
}

#[test]
fn accepts_a_hand_written_file() {
    let text = "
version: 1.0
startTime: 05:00
services:
  - ref: '1A01'
    repeat: {intervalMinutes: 7.5, headcodeIncrement: 2.0, count: 3}
    actions:
      - kind: startNew
        time: 06:00
        rear: {gx: 0, gy: 0.0}
        front: {gx: 1, gy: 0}
      - kind: finishRemainHere
        time: 07:00
        smuggled: true
";
    let parsed = Timetable::from_yaml(text).unwrap();
    assert_eq!(parsed.start_time, t("05:00"));
    let service = &parsed.services[0];
    assert_eq!(service.repeat.unwrap().headcode_increment, 2);
    assert_eq!(action_time(&service.actions[0]), Some(t("06:00")));
    assert_eq!(
        service.actions[1],
        action(json!({ "kind": "finishRemainHere" }))
    );
}

#[test]
fn refuses_what_is_not_a_timetable() {
    for input in [json!("not a timetable"), json!(null), json!([])] {
        assert_eq!(problem(input), "The file is not a timetable.");
    }
    assert_eq!(
        problem(json!({ "version": 2, "startTime": 0, "services": [] })),
        "Unsupported timetable version: 2 (expected 1)."
    );
    assert!(
        Timetable::from_yaml("a: [")
            .unwrap_err()
            .to_string()
            .starts_with("File is not valid YAML.")
    );
}

#[test]
fn names_what_is_wrong() {
    let cases = [
        (json!({ "version": 1, "startTime": 0 }), "services: missing"),
        (
            json!({ "version": 1, "startTime": "half past six", "services": [] }),
            "startTime: expected a clock time (HH:MM or HH:MM:SS)",
        ),
        (
            json!({ "version": 1, "startTime": -60, "services": [] }),
            "startTime: must not be negative",
        ),
        (
            with_action(json!({ "kind": "teleport", "time": 0 })),
            r#"action 1 of "1A01", kind: "teleport" is not a known kind"#,
        ),
        (
            with_action(json!({ "time": 0 })),
            r#"action 1 of "1A01", kind: missing"#,
        ),
        (
            with_action(json!({ "kind": "stop", "location": 42, "arrive": 0 })),
            r#"action 1 of "1A01", location: expected text"#,
        ),
        (
            with_action(json!({ "kind": "startNew", "time": 0,
                "rear": { "gx": 0 }, "front": { "gx": 1, "gy": 0 } })),
            r#"action 1 of "1A01", rear.gy: missing"#,
        ),
        (
            with_action(json!({ "kind": "finishExit", "time": 0 })),
            r#"action 1 of "1A01", exits: missing"#,
        ),
        (
            with_action(
                json!({ "kind": "finishExit", "time": 0, "exits": [{ "gx": 0.5, "gy": 0 }] }),
            ),
            r#"action 1 of "1A01", exits.0.gx: expected a whole number"#,
        ),
        (
            with_action(json!("stop")),
            r#"action 1 of "1A01": expected an action"#,
        ),
        (
            with_service(json!({ "ref": "1A01" })),
            r#""1A01", actions: missing"#,
        ),
        (
            with_service(json!({ "actions": [] })),
            "service 1, ref: missing",
        ),
        (
            with_service(json!({ "ref": "1A01", "actions": [], "repeat":
                { "intervalMinutes": 1, "headcodeIncrement": 0, "count": 1e300 } })),
            r#""1A01", repeat.count: must be within 9007199254740991"#,
        ),
        (
            with_service(json!({ "ref": "1A01", "actions": [], "train": {} })),
            r#""1A01", train.startSpeedKmh: missing; "1A01", train.maxSpeedKmh: missing; "1A01", train.massTonnes: missing; …and 2 more"#,
        ),
    ];
    for (input, message) in cases {
        assert_eq!(
            problem(input),
            format!("The file is not a valid timetable. {message}")
        );
    }
}

#[test]
fn knows_a_timetable_from_a_railway() {
    assert!(is_timetable_document(&two_services()));
    assert!(is_timetable_document(
        &json!({ "version": 999, "services": [null] })
    ));
    for other in [
        json!({ "version": 1, "tracks": [] }),
        json!({ "tracks": [], "services": [] }),
        json!({ "name": "Ashfield" }),
        json!([]),
        json!(null),
    ] {
        assert!(!is_timetable_document(&other), "{other}");
    }
}

/// why: a time that is not a number would break the sorts by time.
#[test]
fn refuses_numbers_that_are_not_finite() {
    let yaml = |start: &str, time: &str, interval: &str| {
        format!(
            "version: 1\nstartTime: {start}\nservices:\n  - ref: 1A01\n    repeat: {{ intervalMinutes: {interval}, headcodeIncrement: 0, count: 1 }}\n    actions:\n      - {{ kind: changeDirection, time: {time} }}\n"
        )
    };
    let json = |start: &str, time: &str, interval: &str| {
        format!(
            r#"{{"version":1,"startTime":{start},"services":[{{"ref":"1A01","repeat":{{"intervalMinutes":{interval},"headcodeIncrement":0,"count":1}},"actions":[{{"kind":"changeDirection","time":{time}}}]}}]}}"#
        )
    };
    let read_yaml = |text: String| {
        crate::yaml::from_str::<Value>(&text)
            .ok()
            .and_then(|value| parse_timetable(value).ok())
    };
    let read_json = |text: String| {
        serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|value| parse_timetable(value).ok())
    };
    assert!(read_yaml(yaml("0", "1", "1")).is_some());
    assert!(read_json(json("0", "1", "1")).is_some());
    let mut accepted = Vec::new();
    for bad in [".nan", ".inf", "-.inf", "1e999", "-1e999"] {
        for (place, text) in [
            ("start", yaml(bad, "1", "1")),
            ("action", yaml("0", bad, "1")),
            ("interval", yaml("0", "1", bad)),
        ] {
            if let Some(timetable) = read_yaml(text) {
                accepted.push(format!("YAML {place} {bad}: {timetable:?}"));
            }
        }
    }
    for bad in ["1e999", "-1e999"] {
        for (place, text) in [
            ("start", json(bad, "1", "1")),
            ("action", json("0", bad, "1")),
            ("interval", json("0", "1", bad)),
        ] {
            if read_json(text).is_some() {
                accepted.push(format!("JSON {place} {bad}"));
            }
        }
    }
    assert_eq!(accepted, Vec::<String>::new());
}
