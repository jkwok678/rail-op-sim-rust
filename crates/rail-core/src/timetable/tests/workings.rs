use super::*;

const REAR: Cell = Cell { gx: 0, gy: 0 };

fn start() -> Value {
    json!({ "kind": "startNew", "time": 0, "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } })
}

fn of(reference: &str, actions: Value) -> Service {
    service(json!({ "ref": reference, "actions": actions }))
}

fn repeating(reference: &str, increment: i64, count: i64, actions: Value) -> Service {
    service(json!({ "ref": reference, "actions": actions, "repeat":
        { "intervalMinutes": 20, "headcodeIncrement": increment, "count": count } }))
}

/// Each place as text, a cell as its numbers.
fn places(services: Vec<Service>, reference: &str) -> Vec<String> {
    let timetable = timetable(services);
    let workings = workings_of(&timetable);
    let working = workings
        .iter()
        .find(|w| w.service.reference == reference)
        .unwrap();
    working
        .events
        .iter()
        .map(|event| match event.place {
            None => "-".to_owned(),
            Some(Place::Name(name)) => name.to_owned(),
            Some(Place::Cell(cell)) => cell_text(cell),
        })
        .collect()
}

fn links(services: Vec<Service>) -> Value {
    let timetable = timetable(services);
    let workings = workings_of(&timetable);
    let of = |w: &Working| -> Vec<_> {
        w.events
            .iter()
            .map(|e| e.linked.as_ref().map(|l| (l.headcode.clone(), l.run)))
            .collect()
    };
    json!(workings.iter().map(of).collect::<Vec<_>>())
}

#[test]
fn moves_every_time_and_headcode_on_with_the_run() {
    let timetable = timetable(vec![
        repeating(
            "X-1A01",
            2,
            2,
            json!([
                start(),
                { "kind": "stop", "location": "Alpha", "arrive": 600, "depart": 720 },
                { "kind": "stop", "location": "Beta", "arrive": 1200 },
                { "kind": "finishRemainHere" },
            ]),
        ),
        of("2B01", json!([])),
    ]);
    let workings = workings_of(&timetable);
    let runs: Vec<_> = workings
        .iter()
        .map(|w| (w.headcode.as_str(), w.run))
        .collect();
    assert_eq!(runs, [("1A01", 0), ("1A03", 1), ("1A05", 2), ("2B01", 0)]);
    let events: Vec<_> = workings[2]
        .events
        .iter()
        .map(|e| {
            (
                e.action_index,
                e.time,
                e.stop_times.map(|t| (t.arrive, t.depart)),
                event_end_time(e),
            )
        })
        .collect();
    assert_eq!(
        events,
        [
            (0, Some(2400.0), None, Some(2400.0)),
            (
                1,
                Some(3000.0),
                Some((Some(3000.0), Some(3120.0))),
                Some(3120.0)
            ),
            (2, Some(3600.0), Some((Some(3600.0), None)), Some(3600.0)),
            (3, None, None, None),
        ]
    );
}

#[test]
fn links_a_shuttle_to_the_run_before_and_after_and_its_ends_to_the_trains_outside() {
    let services = vec![
        of(
            "5F00",
            json!([{ "kind": "finishToShuttle", "time": 0, "nextRef": "2A10" }]),
        ),
        repeating(
            "2A10",
            1,
            2,
            json!([
                { "kind": "startShuttle", "time": 0, "fromRef": "5F00", "otherRef": "2B50" },
                { "kind": "finishNewService", "time": 0, "nextRef": "2B50" },
            ]),
        ),
        repeating(
            "2B50",
            1,
            2,
            json!([
                { "kind": "startNewService", "time": 0, "fromRef": "2A10" },
                { "kind": "finishShuttleNewService", "time": 0, "nextRef": "5T00", "otherRef": "2A10" },
            ]),
        ),
        of(
            "5T00",
            json!([{ "kind": "startFromShuttle", "time": 0, "fromRef": "2B50" }]),
        ),
    ];
    assert_eq!(
        links(services),
        json!([
            [["2A10", 0]],
            [["5F00", 0], ["2B50", 0]],
            [["2B50", 0], ["2B51", 1]],
            [["2B51", 1], ["2B52", 2]],
            [["2A10", 0], ["2A11", 1]],
            [["2A11", 1], ["2A12", 2]],
            [["2A12", 2], ["5T00", 0]],
            [["2B52", 2]],
        ])
    );
}

#[test]
fn has_no_link_where_a_shuttles_train_first_appears_or_finally_stays() {
    let mut first = start();
    first["kind"] = json!("startNewShuttle");
    first["otherRef"] = json!("2B50");
    let last = json!({ "kind": "finishShuttleRemainHere", "time": 60, "otherRef": "2B50" });
    assert_eq!(
        links(vec![repeating("2A10", 0, 1, json!([first, last]))]),
        json!([[null, ["2B50", 1]], [["2B50", 0], null]])
    );
}

#[test]
fn places_an_action_at_the_last_stop_and_an_exit_at_its_cell_only_when_there_is_one() {
    let moving = |exits: Value| {
        let mut train = train();
        train["startSpeedKmh"] = json!(50);
        service(json!({ "ref": "1A01", "train": train, "actions": [
            start(),
            { "kind": "stop", "location": "Alpha", "arrive": 60 },
            { "kind": "changeDirection", "time": 120 },
            { "kind": "stop", "location": "Alpha", "depart": 180 },
            { "kind": "pass", "location": "Junction", "time": 240 },
            { "kind": "finishExit", "time": 300, "exits": exits },
        ] }))
    };
    let exit = json!({ "gx": 9, "gy": 0 });
    assert_eq!(
        places(vec![moving(json!([exit]))], "1A01"),
        ["(0, 0)", "Alpha", "Alpha", "Alpha", "Junction", "(9, 0)"]
    );
    assert_eq!(
        places(vec![moving(json!([exit, REAR]))], "1A01"),
        ["(0, 0)", "Alpha", "Alpha", "Alpha", "Junction", "-"]
    );
}

#[test]
fn starts_a_train_standing_at_its_first_stop_there() {
    let list = json!([
        start(),
        { "kind": "stop", "location": "Alpha", "depart": 60 },
        { "kind": "stop", "location": "Beta", "arrive": 120 },
    ]);
    assert_eq!(
        places(vec![of("1A01", list)], "1A01"),
        ["Alpha", "Alpha", "Beta"]
    );
}

#[test]
fn follows_a_train_back_through_the_service_before() {
    let two = parse_timetable(two_services()).unwrap();
    assert_eq!(
        places(two.services, "2B01"),
        ["Barton", "Ashfield", "(5, 0)"]
    );
}

#[test]
fn reads_the_first_stop_of_a_train_taken_over_elsewhere_as_an_arrival() {
    let timetable = timetable(vec![
        of(
            "1A01",
            json!([
                start(),
                { "kind": "stop", "location": "Alpha", "arrive": 60, "depart": 60 },
                { "kind": "finishNewService", "time": 120, "nextRef": "2B01" },
            ]),
        ),
        of(
            "2B01",
            json!([
                { "kind": "startNewService", "time": 120, "fromRef": "1A01" },
                { "kind": "stop", "location": "Beta", "arrive": 180 },
                { "kind": "finishRemainHere" },
            ]),
        ),
    ]);
    assert_eq!(
        places(timetable.services.clone(), "2B01"),
        ["Alpha", "Beta", "Beta"]
    );
    let times = StopTimes {
        arrive: Some(180.0),
        depart: None,
    };
    assert_eq!(workings_of(&timetable)[1].events[1].stop_times, Some(times));
}

#[test]
fn takes_the_first_stop_a_train_leaves_over_the_cell_the_service_before_began_at() {
    let services = vec![
        of(
            "1A01",
            json!([start(), { "kind": "finishNewService", "time": 120, "nextRef": "2B01" }]),
        ),
        of(
            "2B01",
            json!([
                { "kind": "startNewService", "time": 120, "fromRef": "1A01" },
                { "kind": "stop", "location": "Alpha", "depart": 180 },
                { "kind": "stop", "location": "Beta", "arrive": 240 },
            ]),
        ),
    ];
    assert_eq!(places(services, "2B01"), ["Alpha", "Alpha", "Beta"]);
}

#[test]
fn finds_a_divided_portion_where_its_train_divided() {
    let services = vec![
        of(
            "2B02",
            json!([
                { "kind": "startFromSplit", "time": 120, "fromRef": "1A01" },
                { "kind": "finishRemainHere" },
            ]),
        ),
        of(
            "1A01",
            json!([
                start(),
                { "kind": "stop", "location": "Alpha", "arrive": 60, "depart": 60 },
                { "kind": "rearSplit", "time": 120, "newRef": "2B02" },
                { "kind": "stop", "location": "Beta", "arrive": 180 },
                { "kind": "finishRemainHere" },
            ]),
        ),
    ];
    assert_eq!(places(services, "2B02"), ["Alpha", "Alpha"]);
}

fn passing_on(reference: &str, from: &str, to: &str) -> Service {
    of(
        reference,
        json!([
            { "kind": "startNewService", "time": 0, "fromRef": from },
            { "kind": "finishNewService", "time": 0, "nextRef": to },
        ]),
    )
}

#[test]
fn gives_no_place_to_services_that_only_take_over_from_each_other() {
    let two = vec![
        passing_on("1A01", "1A02", "1A02"),
        passing_on("1A02", "1A01", "1A01"),
    ];
    assert_eq!(places(two, "1A01"), ["-", "-"]);
    assert_eq!(
        places(vec![passing_on("1A01", "gone", "gone")], "1A01"),
        ["-", "-"]
    );
}

#[test]
fn follows_a_train_back_through_thousands_of_services() {
    let mut services: Vec<Service> = (1..20_000)
        .rev()
        .map(|n| passing_on(&n.to_string(), &(n - 1).to_string(), &(n + 1).to_string()))
        .collect();
    services.push(of(
        "0",
        json!([
            start(),
            { "kind": "stop", "location": "Alpha", "arrive": 0, "depart": 0 },
            { "kind": "finishNewService", "time": 0, "nextRef": "1" },
        ]),
    ));
    assert_eq!(places(services, "19999"), ["Alpha", "Alpha"]);
}
