use super::*;

fn railway() -> RailMap {
    line("X-P-P-X", &[(2, "Alpha"), (4, "Beta")])
}

fn start(time: &str) -> Value {
    enters(time, 0, 1)
}

fn leaves(time: &str) -> Value {
    exits(time, 6)
}

fn stop_at_alpha(from: &str, to: &str) -> Value {
    calls("Alpha", from, to)
}

/// why: a train that stands at Alpha all morning, so any other there makes a row.
fn watcher() -> Value {
    train(
        "9Z99",
        &[
            start("08:00"),
            stop_at_alpha("08:00", "12:00"),
            leaves("12:00"),
        ],
    )
}

fn rows_on(map: &RailMap, services: &[Value]) -> Vec<String> {
    analyse_timetable(&timetable(services), map, SAME_MINUTE)
        .occupancy
        .iter()
        .map(|row| {
            let trains: Vec<String> = row
                .trains
                .iter()
                .map(|train| {
                    let mut text = train.reference.clone();
                    if train.run != 0 {
                        text += &format!(" {}", train.run);
                    }
                    if train.remains_here {
                        text += " stays";
                    }
                    text
                })
                .collect();
            let star = if row.overfull { "* " } else { "" };
            format!(
                "{star}{} {}-{}: {}",
                row.location,
                clock(row.from),
                clock(row.to),
                trains.join(", ")
            )
        })
        .collect()
}

fn rows(services: &[Value]) -> Vec<String> {
    rows_on(&railway(), services)
}

fn none() -> [&'static str; 0] {
    []
}

#[test]
fn has_one_row_for_a_stretch_and_stars_it_when_the_trains_outnumber_the_platforms() {
    let services = [
        train(
            "1A01",
            &[
                start("10:00"),
                stop_at_alpha("10:05", "10:20"),
                leaves("10:30"),
            ],
        ),
        train(
            "1A02",
            &[
                start("10:00"),
                stop_at_alpha("10:10", "10:15"),
                leaves("10:31"),
            ],
        ),
    ];
    assert_eq!(rows(&services), ["* Alpha 10:10-10:15: 1A01, 1A02"]);
    let mut two_platforms = line("X-P-P-X", &[]);
    name_cells(&mut two_platforms, &[2, 4], "Alpha", 0);
    assert_eq!(
        rows_on(&two_platforms, &services),
        ["Alpha 10:10-10:15: 1A01, 1A02"]
    );
}

#[test]
fn counts_a_train_that_leaves_in_the_minute_another_arrives() {
    let second = |time| train("1A02", &[start("10:00"), stop_at_alpha(time, "10:09")]);
    let first = train(
        "1A01",
        &[start("10:00"), stop_at_alpha("10:00", "10:05:40")],
    );
    assert_eq!(
        rows(&[first.clone(), second("10:05:10")]),
        ["* Alpha 10:05-10:05: 1A01, 1A02"]
    );
    assert_eq!(rows(&[first, second("10:06")]), none());
}

#[test]
fn counts_a_pass_as_a_moment() {
    let passing = train(
        "1A01",
        &[start("09:00"), passes("Alpha", "09:10"), leaves("09:20")],
    );
    assert_eq!(
        rows(&[watcher(), passing]),
        ["* Alpha 09:10-09:10: 1A01, 9Z99"]
    );
}

#[test]
fn counts_a_created_train_from_its_start_but_an_entering_one_for_a_moment() {
    let start = enters("09:00", 2, 3);
    let mut created = train(
        "1A01",
        &[start.clone(), departs("Alpha", "09:10"), leaves("09:20")],
    );
    created["train"]["startSpeedKmh"] = json!(0);
    assert_eq!(
        rows(&[watcher(), created]),
        ["* Alpha 09:00-09:10: 1A01, 9Z99"]
    );
    let entering = train("1A01", &[start, calls("Beta", "09:10", "09:12")]);
    assert_eq!(
        rows(&[watcher(), entering]),
        ["* Alpha 09:00-09:00: 1A01, 9Z99"]
    );
}

#[test]
fn reads_a_lone_time_where_the_train_already_stands_as_its_departure() {
    let reverses = train(
        "1A01",
        &[
            start("09:00"),
            arrives("Alpha", "09:05"),
            timed("changeDirection", "09:07"),
            arrives("Alpha", "09:10"),
            leaves("09:20"),
        ],
    );
    assert_eq!(
        rows(&[watcher(), reverses]),
        ["* Alpha 09:05-09:10: 1A01, 9Z99"]
    );
}

fn stays_from(reference: &str, time: &str) -> Value {
    train(
        reference,
        &[start("09:00"), arrives("Alpha", time), stays()],
    )
}

#[test]
fn keeps_a_train_that_stays_until_the_last_time_and_reports_those_that_stay_once() {
    let calling = |reference, from, to, out| {
        train(
            reference,
            &[start("09:00"), stop_at_alpha(from, to), leaves(out)],
        )
    };
    let fourth = calling("1A04", "09:35", "09:35", "09:50");
    let services = [
        stays_from("1A01", "09:10"),
        stays_from("1A02", "09:20"),
        calling("1A03", "09:30", "09:32", "09:40"),
        fourth.clone(),
    ];
    assert_eq!(
        rows(&services),
        [
            "* Alpha 09:20-09:29: 1A01 stays, 1A02 stays",
            "* Alpha 09:30-09:32: 1A01 stays, 1A02 stays, 1A03",
            "* Alpha 09:35-09:35: 1A01 stays, 1A02 stays, 1A04",
        ]
    );
    assert_eq!(
        rows(&[stays_from("1A01", "09:10"), fourth]),
        ["* Alpha 09:35-09:35: 1A01 stays, 1A04"]
    );
    let watched = rows(&[
        stays_from("1A01", "09:10"),
        stays_from("1A02", "09:20"),
        watcher(),
    ]);
    assert_eq!(
        watched.last().unwrap(),
        "* Alpha 09:20-12:00: 1A01 stays, 1A02 stays, 9Z99"
    );
}

#[test]
fn counts_a_departure_as_the_last_time_in_the_timetable() {
    let staying = |reference, from, to| {
        train(
            reference,
            &[start("09:00"), stop_at_alpha(from, to), stays()],
        )
    };
    assert_eq!(
        rows(&[
            staying("1A01", "09:10", "09:12"),
            staying("1A02", "09:05", "10:00")
        ]),
        ["* Alpha 09:10-10:00: 1A01 stays, 1A02 stays"]
    );
}

#[test]
fn says_a_train_remains_from_when_it_does_not_from_a_pass_before() {
    let returns = train(
        "1A01",
        &[
            start("09:00"),
            passes("Alpha", "09:10"),
            arrives("Alpha", "09:11"),
            stays(),
        ],
    );
    assert_eq!(
        rows(&[watcher(), returns]),
        [
            "* Alpha 09:10-09:10: 1A01, 9Z99",
            "* Alpha 09:11-12:00: 1A01 stays, 9Z99",
        ]
    );
}

#[test]
fn skips_a_service_under_signaller_control() {
    let mut controlled = start("09:00");
    controlled["signallerControl"] = json!(true);
    let shunter = train("1A01", &[controlled, arrives("Alpha", "09:05"), stays()]);
    assert_eq!(rows(&[watcher(), shunter]), none());
}

#[test]
fn stars_any_trains_that_meet_where_there_are_no_platforms() {
    let services = ["1A01", "1A02"].map(|reference| {
        train(
            reference,
            &[start("10:00"), calls("Gone", "10:05", "10:06")],
        )
    });
    let found = analyse_timetable(&timetable(&services), &railway(), SAME_MINUTE).occupancy;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].location, "Gone");
    assert_eq!(found[0].platforms, 0);
    assert!(found[0].overfull);
}

fn takes_over(reference: &str, time: &str, from: &str) -> Value {
    service(
        reference,
        &[
            linked("startNewService", time, "fromRef", from),
            departs("Alpha", "10:15"),
            leaves("10:20"),
        ],
    )
}

#[test]
fn counts_a_train_once_through_a_handover_and_the_wait_after_it() {
    let becomes = |time| {
        train(
            "1A01",
            &[
                start("09:50"),
                arrives("Alpha", "10:00"),
                timed("changeDirection", time),
                linked("finishNewService", time, "nextRef", "2B01"),
            ],
        )
    };
    for time in ["10:00", "10:05"] {
        assert_eq!(
            rows(&[becomes(time), takes_over("2B01", time, "1A01")]),
            none()
        );
    }
    assert_eq!(
        rows(&[
            watcher(),
            becomes("10:05"),
            takes_over("2B01", "10:05", "1A01")
        ]),
        [
            "* Alpha 10:00-10:04: 1A01, 9Z99",
            "* Alpha 10:05-10:15: 2B01, 9Z99",
        ]
    );
}

#[test]
fn is_two_trains_from_a_split_and_one_from_a_join() {
    let services = [
        train(
            "1A01",
            &[
                start("09:50"),
                arrives("Alpha", "10:00"),
                linked("rearSplit", "10:05", "newRef", "2B01"),
                linked("joinedBy", "10:12", "otherRef", "2B01"),
                departs("Alpha", "10:15"),
                leaves("10:20"),
            ],
        ),
        service(
            "2B01",
            &[
                linked("startFromSplit", "10:05", "fromRef", "1A01"),
                linked("finishJoin", "10:12", "otherRef", "1A01"),
            ],
        ),
    ];
    assert_eq!(rows(&services), ["* Alpha 10:05-10:11: 1A01, 2B01"]);
}

#[test]
fn follows_a_shuttle_from_its_feeder_through_its_repeats_to_its_last_service() {
    let mut shuttle = linked("startShuttle", "09:00", "fromRef", "5F00");
    shuttle["otherRef"] = json!("2B50");
    let mut ends = linked("finishShuttleNewService", "09:20", "nextRef", "5T00");
    ends["otherRef"] = json!("2A10");
    let services = [
        watcher(),
        train(
            "5F00",
            &[
                start("08:50"),
                arrives("Alpha", "08:55"),
                linked("finishToShuttle", "09:00", "nextRef", "2A10"),
            ],
        ),
        repeated(
            service(
                "2A10",
                &[
                    shuttle,
                    departs("Alpha", "09:02"),
                    arrives("Beta", "09:08"),
                    linked("finishNewService", "09:10", "nextRef", "2B50"),
                ],
            ),
            20,
        ),
        repeated(
            service(
                "2B50",
                &[
                    linked("startNewService", "09:10", "fromRef", "2A10"),
                    departs("Beta", "09:12"),
                    arrives("Alpha", "09:18"),
                    ends,
                ],
            ),
            20,
        ),
        service(
            "5T00",
            &[
                linked("startFromShuttle", "09:40", "fromRef", "2B50"),
                departs("Alpha", "09:45"),
                leaves("09:50"),
            ],
        ),
    ];
    assert_eq!(
        rows(&services),
        [
            "* Alpha 08:55-08:59: 5F00, 9Z99",
            "* Alpha 09:00-09:02: 2A10, 9Z99",
            "* Alpha 09:18-09:19: 2B50, 9Z99",
            "* Alpha 09:20-09:22: 2A10 1, 9Z99",
            "* Alpha 09:38-09:39: 2B50 1, 9Z99",
            "* Alpha 09:40-09:45: 5T00, 9Z99",
        ]
    );
}

#[test]
fn keeps_a_shuttle_that_ends_by_staying_only_after_its_last_run() {
    let mut created = start("09:00");
    created["kind"] = json!("startNewShuttle");
    created["otherRef"] = json!("2B50");
    let mut shuttle = train(
        "2A10",
        &[
            created,
            departs("Alpha", "09:02"),
            arrives("Beta", "09:08"),
            linked("finishNewService", "09:08", "nextRef", "2B50"),
        ],
    );
    shuttle["train"]["startSpeedKmh"] = json!(0);
    let services = [
        watcher(),
        repeated(shuttle, 20),
        repeated(
            service(
                "2B50",
                &[
                    linked("startNewService", "09:08", "fromRef", "2A10"),
                    departs("Beta", "09:12"),
                    arrives("Alpha", "09:18"),
                    linked("finishShuttleRemainHere", "09:20", "otherRef", "2A10"),
                ],
            ),
            20,
        ),
    ];
    assert_eq!(
        rows(&services),
        [
            "* Alpha 09:00-09:02: 2A10, 9Z99",
            "* Alpha 09:18-09:19: 2B50, 9Z99",
            "* Alpha 09:20-09:22: 2A10 1, 9Z99",
            "* Alpha 09:38-12:00: 2B50 1 stays, 9Z99",
        ]
    );
}
