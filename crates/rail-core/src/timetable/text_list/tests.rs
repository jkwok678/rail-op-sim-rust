use serde_json::{Value, json};

use super::*;
use crate::timetable::{Service, create_empty_timetable, parse_sim_time};

fn t(text: &str) -> f64 {
    parse_sim_time(text).unwrap()
}

fn lookup(cell: Cell) -> CellInfo {
    let name = match cell.gx {
        0 => Some("Northgate"),
        9 | 10 => Some("Southgate"),
        _ => None,
    };
    CellInfo {
        name: name.map(str::to_owned),
        is_exit: cell.gx == 0 || cell.gx >= 8,
    }
}

fn timetable(services: Value) -> Timetable {
    let services: Vec<Service> = serde_json::from_value(services).unwrap();
    Timetable {
        services,
        ..create_empty_timetable(t("05:00"))
    }
}

fn lines_of(services: Value) -> Vec<String> {
    let list = timetable_text_list(&timetable(services), &lookup);
    let lines: Vec<&str> = list.split('\n').collect();
    lines[2..lines.len() - 1]
        .iter()
        .map(|&line| line.to_owned())
        .collect()
}

fn from(kind: &str, time: &str, gx: i32) -> Value {
    json!({ "kind": kind, "time": t(time), "otherRef": "2S50",
        "rear": { "gx": gx, "gy": -2 }, "front": { "gx": gx + 1, "gy": -2 } })
}

fn exit_by(gxs: &[i32]) -> Value {
    let exits: Vec<_> = gxs.iter().map(|gx| json!({ "gx": gx, "gy": -2 })).collect();
    json!({ "kind": "finishExit", "time": t("07:00"), "exits": exits })
}

fn at(location: &str, arrive: Option<&str>, depart: Option<&str>) -> Value {
    let mut stop = json!({ "kind": "stop", "location": location });
    if let Some(arrive) = arrive {
        stop["arrive"] = json!(t(arrive));
    }
    if let Some(depart) = depart {
        stop["depart"] = json!(t(depart));
    }
    stop
}

#[test]
fn writes_a_small_timetable_as_railos_does_repeats_and_all() {
    let repeat = json!({ "intervalMinutes": 30, "headcodeIncrement": 1, "count": 1 });
    let mut written = timetable(json!([
        { "ref": "1A01", "repeat": repeat, "actions": [
            from("startNew", "06:00", 0),
            { "kind": "pass", "time": t("06:05"), "location": "Junction" },
            at("Alpha", Some("06:10"), Some("06:10")),
            at("Beta", Some("06:20"), Some("06:25")),
            at("Gamma", Some("06:30"), None),
            { "kind": "finishNewService", "time": t("06:35"), "nextRef": "2B01" },
        ] },
        { "ref": "2B01", "repeat": repeat, "actions": [
            { "kind": "startNewService", "time": t("06:35"), "fromRef": "1A01" },
            at("Gamma", None, Some("06:40")),
            exit_by(&[8]),
        ] },
    ]));
    written.title = Some("Sundays".to_owned());
    assert_eq!(
        timetable_text_list(&written, &lookup),
        "Timetable: Sundays;  Start time: 05:00

06:00 1A01 Enters at Northgate
06:05 1A01 Passes Junction
06:10 1A01 Arrives & departs Alpha
06:20 1A01 Arrives at Beta
06:25 1A01 Departs from Beta
06:30 1A01 Arrives at Gamma
06:30 1A02 Enters at Northgate
06:35 1A01 At Gamma forms new service 2B01
06:35 1A02 Passes Junction
06:35 2B01 New service at Gamma from 1A01
06:40 1A02 Arrives & departs Alpha
06:40 2B01 Departs from Gamma
06:50 1A02 Arrives at Beta
06:55 1A02 Departs from Beta
07:00 1A02 Arrives at Gamma
07:00 2B01 Exits railway at (8, -2)
07:05 1A02 At Gamma forms new service 2B02
07:05 2B02 New service at Gamma from 1A02
07:10 2B02 Departs from Gamma
07:30 2B02 Exits railway at (8, -2)
"
    );
}

#[test]
fn leaves_the_title_out_when_there_is_none() {
    assert_eq!(
        timetable_text_list(&timetable(json!([])), &lookup),
        "Start time: 05:00\n\n"
    );
}

#[test]
fn words_what_a_train_does_at_a_stop_with_a_stay_at_the_time_before_it() {
    let found = lines_of(json!([{ "ref": "1A01", "actions": [
        from("startNew", "06:00", 3),
        at("Alpha", Some("06:01"), None),
        { "kind": "frontSplit", "time": t("06:02"), "newRef": "1A02",
          "massPercent": 30, "powerPercent": 0 },
        { "kind": "rearSplit", "time": t("06:03"), "newRef": "1A03" },
        { "kind": "joinedBy", "time": t("06:04"), "otherRef": "1A04" },
        { "kind": "changeDirection", "time": t("06:05") },
        { "kind": "changeDescription", "time": t("06:06"), "description": "Stock" },
        { "kind": "changeMaxSpeed", "time": t("06:07"), "maxSpeedKmh": 80 },
        { "kind": "finishRemainHere" },
    ] }]));
    assert_eq!(
        found,
        [
            "06:00 1A01 Created at (3, -2)",
            "06:01 1A01 Arrives at Alpha",
            "06:02 1A01 Splits from front [mass%-power% = 30-0] at Alpha to form 1A02",
            "06:03 1A01 Splits from rear [mass%-power% = 50-50] at Alpha to form 1A03",
            "06:04 1A01 Joined at Alpha by 1A04",
            "06:05 1A01 Changes direction at Alpha",
            "06:06 1A01 Changes description at Alpha",
            "06:07 1A01 Change maximum speed to 80 at Alpha",
            "06:07 1A01 Terminates at Alpha",
        ]
    );
}

#[test]
fn words_a_portion_that_joins_another_train() {
    let found = lines_of(json!([{ "ref": "1A02", "actions": [
        { "kind": "startFromSplit", "time": t("06:02"), "fromRef": "1A01" },
        at("Alpha", None, Some("06:03")),
        at("Beta", Some("06:09"), None),
        { "kind": "finishJoin", "time": t("06:10"), "otherRef": "1A05" },
    ] }]));
    assert_eq!(
        found,
        [
            "06:02 1A02 New service at Alpha split from 1A01",
            "06:03 1A02 Departs from Alpha",
            "06:09 1A02 Arrives at Beta",
            "06:10 1A02 At Beta joins 1A05",
        ]
    );
}

#[test]
fn names_the_way_out() {
    for (gxs, words) in [
        (&[8][..], "at (8, -2)"),
        (&[9], "at Southgate, allowable exit element(s): (9, -2)"),
        (
            &[9, 10],
            "at Southgate, allowable exit element(s): (9, -2) (10, -2)",
        ),
        (&[8, 9], ", allowable exit element(s): (8, -2) (9, -2)"),
    ] {
        let found = lines_of(json!([{ "ref": "1A01", "actions": [exit_by(gxs)] }]));
        let gap = if words.starts_with(',') { "" } else { " " };
        assert_eq!(found, [format!("07:00 1A01 Exits railway{gap}{words}")]);
    }
}

fn repeat_once() -> Value {
    json!({ "intervalMinutes": 60, "headcodeIncrement": 1, "count": 1 })
}

fn shuttle_lines(start: Value, finish: Value) -> Vec<String> {
    let mut lines = lines_of(json!([
        { "ref": "2S10", "repeat": repeat_once(), "actions": [
            start,
            at("Alpha", None, Some("06:05")),
            at("Alpha", Some("06:50"), None),
            finish,
        ] },
        { "ref": "2S50", "repeat": repeat_once(), "actions": [] },
    ]));
    lines.retain(|line| !line.contains("Arrives") && !line.contains("Departs"));
    lines
}

#[test]
fn words_a_shuttle_whose_train_appears_and_stays() {
    let found = shuttle_lines(
        from("startNewShuttle", "06:00", 3),
        json!({ "kind": "finishShuttleRemainHere", "time": t("06:55"), "otherRef": "2S50" }),
    );
    assert_eq!(
        found,
        [
            "06:00 2S10 Created at Alpha",
            "06:55 2S10 At Alpha forms new service 2S51",
            "07:00 2S11 Repeat shuttle service at Alpha from 2S50",
            "07:55 2S11 Terminates shuttle service at Alpha",
        ]
    );
}

#[test]
fn words_a_shuttle_fed_by_one_train_and_handed_to_another() {
    let found = shuttle_lines(
        json!({ "kind": "startShuttle", "time": t("06:00"), "fromRef": "5F00", "otherRef": "2S50" }),
        json!({ "kind": "finishShuttleNewService", "time": t("06:55"),
            "otherRef": "2S50", "nextRef": "5T00" }),
    );
    assert_eq!(
        found,
        [
            "06:00 2S10 New service at Alpha from 5F00",
            "06:55 2S10 At Alpha forms new service 2S51",
            "07:00 2S11 Repeat shuttle service at Alpha from 2S50",
            "07:55 2S11 At Alpha forms new service 5T00",
        ]
    );
}

#[test]
fn words_the_trains_that_feed_a_shuttle_and_follow_it() {
    let mut found = lines_of(json!([
        { "ref": "5F00", "actions": [
            at("Alpha", Some("05:50"), None),
            { "kind": "finishToShuttle", "time": t("06:00"), "nextRef": "2S10" },
        ] },
        { "ref": "5T00", "actions": [
            { "kind": "startFromShuttle", "time": t("07:55"), "fromRef": "2S10" },
            at("Alpha", None, Some("08:00")),
        ] },
        { "ref": "2S10", "repeat": repeat_once(), "actions": [] },
    ]));
    found.retain(|line| line.contains("service"));
    assert_eq!(
        found,
        [
            "06:00 5F00 At Alpha forms new service 2S10",
            "07:55 5T00 New service at Alpha from 2S11",
        ]
    );
}

#[test]
fn ends_a_train_that_stays_after_its_last_departure_not_before_it() {
    let found = lines_of(json!([{ "ref": "1A01", "actions": [
        from("startNew", "06:00", 0),
        at("Alpha", Some("06:10"), Some("06:15")),
        { "kind": "finishRemainHere" },
    ] }]));
    assert_eq!(
        found[found.len() - 2..],
        [
            "06:15 1A01 Departs from Alpha",
            "06:15 1A01 Terminates at Alpha",
        ]
    );
}
