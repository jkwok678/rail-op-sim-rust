//! Timetabled actions announced to the signaller.

use rail_core::map::RailMap;
use rail_core::timetable::{
    Action, ChangeDescription, ChangeMaxSpeed, FinishToShuttle, Service, StartShuttle,
};

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;
use crate::types::LogLevel::{Info, Warning};
use crate::types::{Counters, LogLevel, LogLine};

fn two_stations() -> RailMap {
    named_line("X-P-P-X", &[(&[2], "Ashfield"), (&[4], "Barton")])
}

fn bay() -> RailMap {
    named_line("XPPPP]", &[(&[1, 2, 3, 4], "Bay")])
}

fn lines(map: &RailMap, services: Vec<Service>, seconds: f64) -> Vec<LogLine> {
    run_for(map, services, seconds).drain_log()
}

#[track_caller]
fn level_of(lines: &[LogLine], text: &str) -> LogLevel {
    lines.iter().find(|l| l.text.contains(text)).unwrap().level
}

#[test]
fn a_warned_action_turns_its_one_line_into_a_warning_and_counts_as_usual() {
    let run = |mark: fn(&Action) -> Action| -> (Counters, Vec<LogLine>) {
        let actions = [
            start("06:00", 0, 1),
            arrive("Ashfield", "06:01"),
            pass("Barton", "06:02"),
            finish_exit("06:05", 6),
        ];
        let actions = actions.iter().map(mark).collect();
        let mut s = run_for(&two_stations(), vec![service("1A01", actions)], 600.0);
        (s.state().counters.clone(), s.drain_log())
    };
    let (plain_counters, plain) = run(Action::clone);
    let (counters, warned) = run(warned);
    assert_eq!(warned.len(), plain.len());
    assert_eq!(counters, plain_counters);
    for (warned, plain) in warned.iter().zip(&plain) {
        assert_eq!((warned.level, plain.level), (Warning, Info));
        assert!(warned.text.contains(" WARNING: 1A01 "));
        assert_eq!(warned.text.replace(" WARNING:", ":"), plain.text);
    }
}

#[test]
fn a_train_entering_or_created_is_warned_of() {
    for (map, start, text) in [
        (
            two_stations(),
            start("06:00", 0, 1),
            "entered railway at (0, 0)",
        ),
        (bay(), start("06:00", 1, 2), "created at Bay"),
    ] {
        let first = &lines(&map, vec![service("1A01", vec![warned(&start)])], 60.0)[0];
        assert_eq!(first.level, Warning);
        assert_eq!(first.text, format!("06:00:00 WARNING: 1A01 {text}"));
    }
}

#[test]
fn a_stop_is_warned_of_on_its_arrival_and_not_its_departure() {
    let actions = vec![
        start("06:00", 0, 1),
        warned(&stop("Ashfield", "06:01", "06:02")),
        finish_exit("06:05", 6),
    ];
    let lines = lines(&two_stations(), vec![service("1A01", actions)], 400.0);
    assert_eq!(level_of(&lines, "arrived at Ashfield"), Warning);
    assert_eq!(level_of(&lines, "departed from Ashfield"), Info);
}

#[test]
fn a_stop_with_one_time_at_the_first_location_is_warned_of_on_its_departure() {
    let actions = vec![
        start("06:00", 1, 2),
        warned(&depart("Bay", "06:01")),
        remain_here(),
    ];
    let lines = lines(&bay(), vec![service("1A01", actions)], 120.0);
    assert_eq!(level_of(&lines, "departed from Bay"), Warning);
}

#[test]
fn every_repeat_is_warned_of() {
    let actions = vec![
        start("06:00", 0, 1),
        warned(&pass("Ashfield", "06:01")),
        finish_exit("06:05", 6),
    ];
    let services = vec![repeated(service("1A01", actions), 10.0, 1, 2)];
    let lines = lines(&two_stations(), services, 3600.0);
    let passes = lines.iter().filter(|l| l.text.contains("passed Ashfield"));
    let passes: Vec<_> = passes.map(|l| (l.level, &l.text[9..16])).collect();
    assert_eq!(passes, [(Warning, "WARNING"); 3]);
}

#[test]
fn a_change_of_direction_description_or_speed_is_warned_of() {
    let description = Action::ChangeDescription(ChangeDescription {
        warning: Some(true),
        time: t("06:03"),
        description: "x".to_owned(),
    });
    let speed = Action::ChangeMaxSpeed(ChangeMaxSpeed {
        warning: Some(true),
        time: t("06:04"),
        max_speed_kmh: 40.0,
    });
    let actions = vec![
        start("06:00", 0, 1),
        arrive("Ashfield", "06:01"),
        warned(&change_direction("06:02")),
        description,
        speed,
        depart("Ashfield", "06:30"),
        remain_here(),
    ];
    let lines = lines(&two_stations(), vec![service("1A01", actions)], 600.0);
    for change in [
        "changed direction",
        "changed its description",
        "changed its maximum speed",
    ] {
        assert_eq!(level_of(&lines, change), Warning, "{change}");
    }
}

#[test]
fn a_split_and_the_new_train_are_each_warned_of_by_their_own_action() {
    for split_warned in [true, false] {
        let mut split = front_split("06:00", "2B01");
        let mut created = start_from_split("06:00", "1A01");
        let one = if split_warned {
            &mut split
        } else {
            &mut created
        };
        *one = warned(one);
        let services = vec![
            service("1A01", vec![start("06:00", 1, 2), split, remain_here()]),
            takeover("2B01", vec![created, remain_here()]),
        ];
        let lines = lines(&bay(), services, 60.0);
        let expected = if split_warned {
            (Warning, Info)
        } else {
            (Info, Warning)
        };
        let found = (
            level_of(&lines, "split mass"),
            level_of(&lines, "2B01 created"),
        );
        assert_eq!(found, expected);
    }
}

#[test]
fn a_join_is_warned_of_at_the_train_that_is_joined() {
    let services = vec![
        service(
            "1A01",
            vec![
                start("06:00", 1, 2),
                warned(&joined_by("06:00", "1B01")),
                remain_here(),
            ],
        ),
        service(
            "1B01",
            vec![start("06:00", 3, 4), finish_join("06:00", "1A01")],
        ),
    ];
    let lines = lines(&bay(), services, 60.0);
    assert_eq!(level_of(&lines, "1A01 joined by 1B01"), Warning);
}

#[test]
fn a_change_of_service_is_warned_of() {
    let to_shuttle = Action::FinishToShuttle(FinishToShuttle {
        warning: None,
        time: t("06:00"),
        next_ref: "1B01".to_owned(),
    });
    let shuttle = Action::StartShuttle(StartShuttle {
        warning: None,
        time: t("06:00"),
        from_ref: "1A01".to_owned(),
        other_ref: "1B02".to_owned(),
    });
    for (finish, start_next) in [
        (
            finish_new_service("06:00", "1B01"),
            start_new_service("06:00", "1A01"),
        ),
        (to_shuttle, shuttle),
    ] {
        let services = vec![
            service("1A01", vec![start("06:00", 1, 2), warned(&finish)]),
            takeover("1B01", vec![start_next, remain_here()]),
        ];
        let lines = lines(&bay(), services, 120.0);
        assert_eq!(level_of(&lines, "became new service 1B01"), Warning);
    }
}

#[test]
fn each_turn_of_a_shuttle_and_its_end_are_warned_of() {
    let actions = vec![
        start_shuttle(1, 2, "1A01"),
        warned(&finish_shuttle("06:10", "1A01")),
    ];
    let services = vec![repeated(service("1A01", actions), 10.0, 1, 1)];
    let lines = lines(&bay(), services, 1500.0);
    assert_eq!(level_of(&lines, "1A01 became new service 1A02"), Warning);
    assert_eq!(level_of(&lines, "1A02 terminated"), Warning);
}
