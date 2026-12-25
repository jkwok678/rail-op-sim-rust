use super::*;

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

/// Every line of every run, as RailOS's text list writes one.
fn lines(services: Value) -> Vec<String> {
    let services = services.as_array().unwrap().iter().cloned().map(service);
    let timetable = timetable(services.collect());
    workings_of(&timetable)
        .iter()
        .flat_map(|working| {
            working_lines(working, &lookup).into_iter().map(|line| {
                let mut text = format!(
                    "{} {} {}",
                    format_sim_time(line.time, false),
                    working.headcode,
                    line.words
                );
                if let Some(other) = line.other_headcode {
                    text += &format!(" {other}");
                }
                if line.ends_shuttle {
                    text += " (ends)";
                }
                text
            })
        })
        .collect()
}

fn starts(kind: &str, gx: i32) -> Value {
    json!({ "kind": kind, "time": t("06:00"), "otherRef": "2S50",
        "rear": { "gx": gx, "gy": -2 }, "front": { "gx": gx + 1, "gy": -2 } })
}

fn exit_by(gxs: &[i32]) -> Value {
    let exits: Vec<_> = gxs.iter().map(|gx| json!({ "gx": gx, "gy": -2 })).collect();
    json!({ "kind": "finishExit", "time": t("07:00"), "exits": exits })
}

#[test]
fn words_a_small_timetable_repeats_and_all() {
    let repeat = json!({ "intervalMinutes": 30, "headcodeIncrement": 1, "count": 1 });
    let found = lines(json!([
        { "ref": "1A01", "repeat": repeat, "actions": [
            starts("startNew", 0),
            { "kind": "pass", "time": t("06:05"), "location": "Junction" },
            { "kind": "stop", "location": "Alpha", "arrive": t("06:10"), "depart": t("06:10") },
            { "kind": "stop", "location": "Beta", "arrive": t("06:20"), "depart": t("06:25") },
            { "kind": "stop", "location": "Gamma", "arrive": t("06:30") },
            { "kind": "finishNewService", "time": t("06:35"), "nextRef": "2B01" },
        ] },
        { "ref": "2B01", "actions": [
            { "kind": "startNewService", "time": t("06:35"), "fromRef": "1A01" },
            { "kind": "stop", "location": "Gamma", "depart": t("06:40") },
            exit_by(&[8]),
        ] },
    ]));
    assert_eq!(
        found,
        [
            "06:00 1A01 Enters at Northgate",
            "06:05 1A01 Passes Junction",
            "06:10 1A01 Arrives & departs Alpha",
            "06:20 1A01 Arrives at Beta",
            "06:25 1A01 Departs from Beta",
            "06:30 1A01 Arrives at Gamma",
            "06:35 1A01 At Gamma forms new service 2B01",
            "06:30 1A02 Enters at Northgate",
            "06:35 1A02 Passes Junction",
            "06:40 1A02 Arrives & departs Alpha",
            "06:50 1A02 Arrives at Beta",
            "06:55 1A02 Departs from Beta",
            "07:00 1A02 Arrives at Gamma",
            "07:05 1A02 At Gamma forms new service 2B01",
            "06:35 2B01 New service at Gamma from 1A01",
            "06:40 2B01 Departs from Gamma",
            "07:00 2B01 Exits railway at (8, -2)",
        ]
    );
}

#[test]
fn words_what_a_train_does_at_a_stop_with_a_stay_at_the_time_before_it() {
    let found = lines(json!([{ "ref": "1A01", "actions": [
        starts("startNew", 3),
        { "kind": "stop", "location": "Alpha", "arrive": t("06:01") },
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
fn ends_a_train_that_stays_after_its_last_departure() {
    let found = lines(json!([{ "ref": "1A01", "actions": [
        starts("startNew", 0),
        { "kind": "stop", "location": "Alpha", "arrive": t("06:10"), "depart": t("06:15") },
        { "kind": "finishRemainHere" },
    ] }]));
    assert_eq!(
        found[2..],
        [
            "06:15 1A01 Departs from Alpha",
            "06:15 1A01 Terminates at Alpha"
        ]
    );
}

#[test]
fn words_a_portion_that_joins_another_train() {
    let found = lines(json!([{ "ref": "1A02", "actions": [
        { "kind": "startFromSplit", "time": t("06:02"), "fromRef": "1A01" },
        { "kind": "stop", "location": "Alpha", "depart": t("06:03") },
        { "kind": "stop", "location": "Beta", "arrive": t("06:09") },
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
        (&[8][..], " at (8, -2)"),
        (&[9], " at Southgate, allowable exit element(s): (9, -2)"),
        (
            &[9, 10],
            " at Southgate, allowable exit element(s): (9, -2) (10, -2)",
        ),
        (&[8, 9], ", allowable exit element(s): (8, -2) (9, -2)"),
    ] {
        assert_eq!(
            lines(json!([{ "ref": "1A01", "actions": [exit_by(gxs)] }])),
            [format!("07:00 1A01 Exits railway{words}")]
        );
    }
}

fn shuttle(start: Value, finish: Value) -> Vec<String> {
    let repeat = json!({ "intervalMinutes": 60, "headcodeIncrement": 1, "count": 1 });
    let mut found = lines(json!([
        { "ref": "2S10", "repeat": repeat, "actions": [
            start,
            { "kind": "stop", "location": "Alpha", "depart": t("06:05") },
            { "kind": "stop", "location": "Alpha", "arrive": t("06:50") },
            finish,
        ] },
        { "ref": "2S50", "repeat": repeat, "actions": [] },
        { "ref": "5F00", "actions": [
            { "kind": "stop", "location": "Alpha", "arrive": t("05:50") },
            { "kind": "finishToShuttle", "time": t("06:00"), "nextRef": "2S10" },
        ] },
        { "ref": "5T00", "actions": [
            { "kind": "startFromShuttle", "time": t("07:55"), "fromRef": "2S10" },
            { "kind": "stop", "location": "Alpha", "depart": t("08:00") },
        ] },
    ]));
    found.retain(|line| !line.contains("Arrives") && !line.contains("Departs"));
    found
}

#[test]
fn words_a_shuttle_whose_train_appears_and_stays() {
    let finish =
        json!({ "kind": "finishShuttleRemainHere", "time": t("06:55"), "otherRef": "2S50" });
    assert_eq!(
        shuttle(starts("startNewShuttle", 3), finish)[..4],
        [
            "06:00 2S10 Created at Alpha",
            "06:55 2S10 At Alpha forms new service 2S51",
            "07:00 2S11 Repeat shuttle service at Alpha from 2S50",
            "07:55 2S11 Terminates shuttle service at Alpha (ends)",
        ]
    );
}

#[test]
fn words_a_shuttle_fed_by_one_train_and_handed_to_another() {
    let start = json!({ "kind": "startShuttle", "time": t("06:00"), "fromRef": "5F00", "otherRef": "2S50" });
    let finish = json!({ "kind": "finishShuttleNewService", "time": t("06:55"),
        "otherRef": "2S50", "nextRef": "5T00" });
    assert_eq!(
        shuttle(start, finish),
        [
            "06:00 2S10 New service at Alpha from 5F00",
            "06:55 2S10 At Alpha forms new service 2S51",
            "07:00 2S11 Repeat shuttle service at Alpha from 2S50",
            "07:55 2S11 At Alpha forms new service 5T00",
            "06:00 5F00 At Alpha forms new service 2S10",
            "07:55 5T00 New service at Alpha from 2S11",
        ]
    );
}
