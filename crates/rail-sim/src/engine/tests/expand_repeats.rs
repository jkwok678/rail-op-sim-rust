use rail_core::map::RailMap;
use rail_core::timetable::{
    Action, Service, Timetable, expand_repeats, validate_timetable_structure,
};
use serde_json::{Value, json};

use crate::fixtures::actions::*;
use crate::fixtures::{line, name_cells, service, session_with, t, timetable};
use crate::types::{LogLine, SimCommand};

fn action(value: Value) -> Action {
    serde_json::from_value(value).unwrap()
}

/// With its own train, and three more runs at 20-minute intervals.
fn repeating(reference: &str, actions: Vec<Action>) -> Service {
    let repeat = json!({ "intervalMinutes": 20, "headcodeIncrement": 2, "count": 3 });
    Service {
        repeat: serde_json::from_value(repeat).unwrap(),
        ..service(reference, actions)
    }
}

fn takes_over(service: Service) -> Service {
    Service {
        train: None,
        ..service
    }
}

fn through() -> RailMap {
    let mut map = line("X-P-P-X");
    name_cells(&mut map, &[2], 0, "Ashfield");
    name_cells(&mut map, &[4], 0, "Barton");
    map
}

fn bay() -> RailMap {
    let mut map = line("XPPPP]");
    name_cells(&mut map, &[1, 2, 3, 4], 0, "Bay");
    map
}

/// Ashfield at 1 and 2, Barton at 5 and 6, buffers at each end.
fn branch() -> RailMap {
    let mut map = line("[PP--PP]");
    name_cells(&mut map, &[1, 2], 0, "Ashfield");
    name_cells(&mut map, &[5, 6], 0, "Barton");
    map
}

fn plain(reference: &str) -> Service {
    let actions = vec![
        start("06:00", 0, 1),
        action(
            json!({ "kind": "stop", "location": "Ashfield", "arrive": t("06:01"),
            "depart": t("06:02"), "minDwellSeconds": 40 }),
        ),
        action(
            json!({ "kind": "pass", "time": t("06:03"), "location": "Barton", "warning": true }),
        ),
        finish_exit("06:05", 6),
    ];
    repeating(reference, actions)
}

/// A split whose rear portion, by the side it is at, turns and leaves first or second.
fn split(kind: &str, [first, second]: [&str; 2]) -> Vec<Service> {
    let divide = action(json!({ "kind": kind, "time": t("06:01"), "newRef": "2B01",
        "massPercent": 30, "powerPercent": 40, "warning": true }));
    let from = action(json!({ "kind": "startFromSplit", "time": t("06:01"), "fromRef": "1A00" }));
    let whole = vec![
        start("06:00", 1, 2),
        divide,
        change_direction(first),
        finish_exit("06:08", 0),
    ];
    let portion = vec![from, change_direction(second), finish_exit("06:08", 0)];
    vec![
        repeating("1A00", whole),
        takes_over(repeating("2B01", portion)),
    ]
}

fn join() -> Vec<Service> {
    let joined = action(json!({ "kind": "joinedBy", "time": t("06:01"), "otherRef": "2B01" }));
    let joins = action(json!({ "kind": "finishJoin", "time": t("06:01"), "otherRef": "1A00" }));
    let whole = vec![
        start("06:00", 1, 2),
        joined,
        change_direction("06:03"),
        finish_exit("06:05", 0),
    ];
    vec![
        repeating("1A00", whole),
        repeating("2B01", vec![start("06:00", 3, 4), joins]),
    ]
}

fn chain() -> Vec<Service> {
    let empty =
        action(json!({ "kind": "changeDescription", "time": t("06:05"), "description": "Empty" }));
    let first = vec![
        start("06:00", 0, 1),
        arrive("Bay", "06:01"),
        finish_new_service("06:04", "2B01"),
    ];
    let second = vec![
        start_new_service("06:04", "1A00"),
        change_direction("06:04"),
        finish_new_service("06:05", "5C00"),
    ];
    let third = vec![
        start_new_service("06:05", "2B01"),
        empty,
        finish_exit("06:07", 0),
    ];
    vec![
        takes_over(repeating("2B01", second)),
        repeating("1A00", first),
        takes_over(repeating("5C00", third)),
    ]
}

fn outward(first: Value) -> Service {
    let actions = vec![
        action(first),
        depart("Ashfield", "06:02"),
        arrive("Barton", "06:04"),
        finish_new_service("06:06", "1A01"),
    ];
    repeating("1A00", actions)
}

fn inward(last: Value) -> Service {
    let actions = vec![
        start_new_service("06:06", "1A00"),
        change_direction("06:07"),
        depart("Barton", "06:08"),
        arrive("Ashfield", "06:10"),
        change_direction("06:15"),
        action(last),
    ];
    takes_over(repeating("1A01", actions))
}

fn created() -> Value {
    json!({ "kind": "startNewShuttle", "time": t("06:00"), "otherRef": "1A01",
        "rear": { "gx": 1, "gy": 0 }, "front": { "gx": 2, "gy": 0 } })
}

fn hands_over() -> Value {
    json!({ "kind": "finishShuttleNewService", "time": t("06:20"), "otherRef": "1A00",
        "nextRef": "5Y00" })
}

fn finisher() -> Service {
    let from = json!({ "kind": "startFromShuttle", "time": t("07:20"), "fromRef": "1A01" });
    let actions = vec![
        action(from),
        depart("Ashfield", "07:22"),
        arrive("Barton", "07:24"),
        remain_here(),
    ];
    takes_over(service("5Y00", actions))
}

fn fed_shuttle() -> Vec<Service> {
    let to = json!({ "kind": "finishToShuttle", "time": t("06:00"), "nextRef": "1A00" });
    let fed = json!({ "kind": "startShuttle", "time": t("06:00"), "fromRef": "5X00",
        "otherRef": "1A01" });
    vec![
        service("5X00", vec![start("05:55", 1, 2), action(to)]),
        takes_over(outward(fed)),
        inward(hands_over()),
        finisher(),
    ]
}

fn early(services: Vec<Service>) -> Timetable {
    Timetable {
        start_time: t("05:30"),
        ..timetable(services)
    }
}

/// The timetable with its repeats written out, after checking both.
fn expanded(before: &Timetable, reference: &str) -> Timetable {
    assert_eq!(validate_timetable_structure(before), []);
    let after = expand_repeats(before, reference).unwrap();
    assert_eq!(validate_timetable_structure(&after), []);
    after
}

fn log_of(map: &RailMap, timetable: Timetable) -> Vec<LogLine> {
    let mut s = session_with(map, timetable);
    s.handle(SimCommand::Run);
    s.advance(3.0 * 3600.0);
    s.drain_log()
}

#[test]
fn an_expanded_timetable_plays_the_same() {
    let handing_over = vec![inward(hands_over()), finisher(), outward(created())];
    for (name, map, services, count) in [
        ("plain repeats", through(), vec![plain("1A00")], 4),
        (
            "a front split",
            bay(),
            split("frontSplit", ["06:03", "06:06"]),
            8,
        ),
        (
            "a rear split",
            bay(),
            split("rearSplit", ["06:06", "06:03"]),
            8,
        ),
        ("a join", bay(), join(), 8),
        ("a chain of next services", bay(), chain(), 12),
        ("a shuttle that hands over", branch(), handing_over, 9),
        ("a shuttle with a feeder", branch(), fed_shuttle(), 10),
    ] {
        let before = early(services);
        let after = expanded(&before, "1A00");
        assert_eq!(after.services.len(), count, "{name}");
        assert!(after.services.iter().all(|s| s.repeat.is_none()), "{name}");

        let log = log_of(&map, before);
        assert!(log.len() > 8, "{name}");
        for line in &log {
            for wrong in ["waiting", "failed", "ERROR"] {
                assert!(!line.text.contains(wrong), "{name}: {}", line.text);
            }
        }
        assert_eq!(log_of(&map, after), log, "{name}");
    }
}

#[test]
fn a_shuttle_that_stays_at_the_end_plays_the_same_but_for_the_time_it_terminates() {
    let stays = json!({ "kind": "finishShuttleRemainHere", "time": t("06:20"),
        "otherRef": "1A00" });
    let before = early(vec![outward(created()), inward(stays)]);
    let after = expanded(&before, "1A01");
    let mut log = log_of(&branch(), before);
    let mut written_out = log_of(&branch(), after);
    // why: an ordinary finish of this kind has no time, so the train does not wait for 07:20.
    let last = log.pop().unwrap().text;
    assert_eq!(last, "07:20:00: 1A07 terminated at Ashfield");
    let last = written_out.pop().unwrap().text;
    assert_eq!(last, "07:15:00: 1A07 terminated at Ashfield");
    assert_eq!(written_out, log);
}

#[test]
fn a_service_given_free_references_plays_the_same() {
    for (reference, increment) in [("1A05", 0), ("1A98", 1), ("LV1A05", 2)] {
        let mut first = plain(reference);
        first.repeat.as_mut().unwrap().headcode_increment = increment;
        let taken = service("1A01", vec![start("09:00", 0, 1), remain_here()]);
        let before = early(vec![first, taken]);
        let after = expanded(&before, reference);
        let log = log_of(&through(), before);
        assert_eq!(log_of(&through(), after), log, "{reference}");
    }
}
