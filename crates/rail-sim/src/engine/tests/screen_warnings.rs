//! The log lines RailOS also shows over the map.

use rail_core::map::RailMap;
use rail_core::timetable::{Service, TrainSpec};

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;

fn bay() -> RailMap {
    named_line("XPPPP]", &[(&[1, 2, 3, 4], "Bay")])
}

#[track_caller]
fn assert_shown(map: &RailMap, services: Vec<Service>, seconds: f64, expected: &[&str]) {
    let lines = run_for(map, services, seconds).drain_log();
    assert_eq!(on_screen(&lines), expected);
}

#[test]
fn a_blocked_start_is_shown_once_and_not_the_lines_beside_it() {
    let services =
        ["1A01", "1B01"].map(|name| service(name, vec![start("06:00", 1, 2), remain_here()]));
    let blocked = "06:00:00: 1B01 is unable to start: its start position is occupied.";
    assert_shown(&bay(), services.into(), 300.0, &[blocked]);
}

#[test]
fn a_split_that_cannot_happen_is_shown() {
    let map = named_line("XPP", &[(&[1, 2], "Short")]);
    let actions = vec![
        start("06:00", 1, 2),
        front_split("06:00", "2B01"),
        remain_here(),
    ];
    let short = "06:00:30: 1A01 failed to split - location too short at Short";
    assert_shown(&map, vec![service("1A01", actions)], 120.0, &[short]);
}

#[test]
fn a_train_waiting_to_join_is_shown() {
    let actions = vec![start("06:00", 1, 2), finish_join("06:00", "1A01")];
    let waiting = "06:00:30: 1B01 waiting to join 1A01 at Bay";
    assert_shown(&bay(), vec![service("1B01", actions)], 300.0, &[waiting]);
}

#[test]
fn a_train_with_no_power_to_depart_is_shown() {
    let map = named_line("X-PP---X", &[(&[2, 3], "Ashfield")]);
    let actions = vec![
        start("06:00", 2, 3),
        depart("Ashfield", "06:01"),
        finish_exit("06:05", 7),
    ];
    let mut powerless = service("1A01", actions);
    powerless.train = Some(TrainSpec {
        power_kw: 0.0,
        ..TRAIN
    });
    let stuck = "06:01:00: 1A01 can't depart because it has no power at Ashfield";
    assert_shown(&map, vec![powerless], 300.0, &[stuck]);
}

#[test]
fn a_service_that_cannot_be_run_is_not_shown() {
    assert_shown(
        &bay(),
        vec![service("1A01", vec![remain_here()])],
        60.0,
        &[],
    );
}
