use serde_json::{Value, json};

use super::*;
use crate::timetable::{create_empty_timetable, parse_sim_time};

fn t(text: &str) -> f64 {
    parse_sim_time(text).unwrap()
}

fn lookup(cell: Cell) -> CellInfo {
    CellInfo {
        name: (cell.gx == 0).then(|| "Northgate, \"Up\"".to_owned()),
        is_exit: cell.gx == 0,
    }
}

fn timetable(services: Value) -> Timetable {
    let services: Vec<Service> = serde_json::from_value(services).unwrap();
    Timetable {
        services,
        ..create_empty_timetable(t("05:00"))
    }
}

fn rows_of(services: Value) -> Vec<String> {
    let csv = timetable_spreadsheet(&timetable(services), &lookup);
    csv.split("\r\n").skip(2).map(str::to_owned).collect()
}

fn train(mass: f64, power: f64, brake: f64, speed: f64) -> Value {
    json!({ "startSpeedKmh": 0, "maxSpeedKmh": speed, "massTonnes": mass,
        "brakeForceTonnes": brake, "powerKw": power })
}

fn start(kind: &str) -> Value {
    json!({ "kind": kind, "time": t("06:00"), "otherRef": "2S50",
        "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } })
}

#[test]
fn writes_a_small_timetable_as_railos_does_in_list_order() {
    let mut written = timetable(json!([
        { "ref": "2B01", "description": "Gamma to Delta", "actions": [
            { "kind": "startNewService", "time": t("06:35"), "fromRef": "1A01" },
            { "kind": "stop", "location": "Gamma", "depart": t("06:40") },
            { "kind": "stop", "location": "Delta", "arrive": t("06:50") },
            { "kind": "finishRemainHere" },
        ] },
        { "ref": "1A01", "description": "Northgate to Gamma",
          "train": train(200.0, 2000.0, 100.0, 120.0),
          "repeat": { "intervalMinutes": 60, "headcodeIncrement": 1, "count": 2 },
          "actions": [
            start("startNew"),
            { "kind": "stop", "location": "Beta", "arrive": t("06:20"), "depart": t("06:25") },
            { "kind": "stop", "location": "Gamma", "arrive": t("06:30") },
            { "kind": "finishNewService", "time": t("06:35"), "nextRef": "2B01" },
        ] },
    ]));
    written.title = Some("Sundays".to_owned());
    let csv = timetable_spreadsheet(&written, &lookup);
    assert_eq!(
        csv.split("\r\n").collect::<Vec<_>>(),
        [
            "\u{feff}\"Timetable: Sundays;  Start time: 05:00\"",
            "",
            "Gamma to Delta",
            ",2B01",
            "",
            "New service at Gamma from,1A01 at 06:35",
            "Departs from Gamma,06:40",
            "Arrives at Delta,06:50",
            "Terminates at Delta,06:50",
            "",
            "",
            "\"Northgate to Gamma; Mass 200Te; Power 2000kW; Brake force 100Te; Maximum speed 120 km/h\"",
            ",1A01,1A02,1A03",
            "",
            "\"Enters at Northgate, \"\"Up\"\"\",06:00,07:00,08:00",
            "Arrives at Beta,06:20,07:20,08:20",
            "Departs from Beta,06:25,07:25,08:25",
            "Arrives at Gamma,06:30,07:30,08:30",
            "At Gamma forms new service,2B01 at 06:35,2B01 at 07:35,2B01 at 08:35",
            "",
            "",
            "",
        ]
    );
}

#[test]
fn names_a_shuttles_rows_after_its_first_run_and_says_where_its_last_run_ends() {
    let repeat = json!({ "intervalMinutes": 60, "headcodeIncrement": 1, "count": 1 });
    let rows = rows_of(json!([
        { "ref": "2S10", "repeat": repeat, "actions": [
            start("startNewShuttle"),
            { "kind": "stop", "location": "Alpha", "depart": t("06:05") },
            { "kind": "finishShuttleRemainHere", "time": t("06:55"), "otherRef": "2S50" },
        ] },
        { "ref": "2S50", "repeat": repeat, "actions": [] },
    ]));
    assert_eq!(
        rows[..6],
        [
            "",
            ",2S10,2S11",
            "",
            "\"Enters at Northgate, \"\"Up\"\"\",06:00,2S50 at 07:00",
            "Departs from Alpha,06:05,07:05",
            "At Alpha forms new service,2S51 at 06:55,End at 07:55",
        ]
    );
}

#[test]
fn leaves_out_a_figure_of_nought() {
    let rows = rows_of(json!([
        { "ref": "1A01", "description": "Wagons", "train": train(40.6, 0.0, 0.0, 0.0),
          "actions": [] },
    ]));
    assert_eq!(rows[0], "\"Wagons; Mass 41Te\"");
}

#[test]
fn says_nothing_of_a_train_with_no_description() {
    let rows = rows_of(json!([
        { "ref": "1A01", "train": train(40.6, 0.0, 0.0, 0.0), "actions": [] },
    ]));
    assert_eq!(rows[0], "");
}
