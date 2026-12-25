use rail_core::map::RailMap;
use rail_core::timetable::{
    Action, FinishShuttleRemainHere, Repeat, Service, Split, StartFromSplit, StartNewShuttle,
};

use crate::fixtures::actions::*;
use crate::fixtures::{Session, cell, line, name_cells, service, session_with, t, timetable};
use crate::score::performance_at;
use crate::types::{RunStatus, SimCommand, TrainId, TrainStatus, Unreached, WorkingRef};

const TWICE_MORE: Option<Repeat> = Some(Repeat {
    interval_minutes: 10.0,
    headcode_increment: 1,
    count: 2,
});

/// What is late at a time, put there without playing up to it.
fn unreached_at(s: &mut Session, time: &str) -> Unreached {
    s.state_mut().time = t(time);
    s.view().scoring.unreached
}

fn booked(times: &[&str]) -> Unreached {
    Unreached {
        count: times.len() as f64,
        booked_sum: times.iter().map(|time| t(time)).sum(),
    }
}

fn two_stations() -> RailMap {
    let mut map = line("X--P--P--X");
    name_cells(&mut map, &[3], 0, "Ashfield");
    name_cells(&mut map, &[6], 0, "Barton");
    map
}

/// 3A01 runs Ashfield then Barton, repeated twice more at ten-minute intervals.
fn pending() -> Session {
    let actions = vec![
        start("06:10", 0, 1),
        stop("Ashfield", "06:15", "06:16"),
        stop("Barton", "06:25", "06:26"),
        finish_exit("06:30", 9),
    ];
    let service = Service {
        repeat: TWICE_MORE,
        ..service("3A01", actions)
    };
    session_with(&two_stations(), timetable(vec![service]))
}

#[test]
fn counts_nothing_before_a_service_is_due_to_start() {
    assert_eq!(unreached_at(&mut pending(), "06:09"), booked(&[]));
}

#[test]
fn counts_a_stop_for_a_service_not_started_once_its_departure_has_passed_too() {
    let mut s = pending();
    // why: at 06:15:30 Ashfield was booked 06:15 but the departure at 06:16 is ahead, and RailOS stops looking there.
    assert_eq!(unreached_at(&mut s, "06:15:30"), booked(&[]));
    assert_eq!(unreached_at(&mut s, "06:20"), booked(&["06:15"]));
}

#[test]
fn counts_every_repeat_that_is_due_each_at_its_own_booked_time() {
    let mut s = pending();
    // First repeat: Ashfield and Barton, as its departure at 06:26 has passed. Second: Ashfield.
    // The third starts at 06:30 and is not due.
    let expected = booked(&["06:15", "06:25", "06:25"]);
    assert_eq!(unreached_at(&mut s, "06:27"), expected);
    let view = s.view();
    let performance = performance_at(view.time, &view.counters, &view.scoring);
    assert_eq!(performance.unreached.count, 3.0);
    // 12 + 2 + 2 minutes late.
    assert_eq!(performance.unreached.late_mins, 16.0);
}

#[test]
fn counts_a_running_trains_later_stops_and_nothing_while_it_stands() {
    let actions = vec![
        start("06:00", 2, 3),
        stop("Ashfield", "06:00", "06:02"),
        stop("Barton", "06:05", "06:06"),
        finish_exit("06:10", 9),
    ];
    let mut s = session_with(&two_stations(), timetable(vec![service("1A01", actions)]));
    s.handle(SimCommand::Run);
    s.advance(1.0);
    let id = TrainId(1);
    assert_eq!(s.train(id).status, TrainStatus::Dwelling);
    assert_eq!(unreached_at(&mut s, "06:30"), booked(&[]));

    let train = s.train_mut(id);
    train.status = TrainStatus::Running;
    train.working.at = None;
    // why: the pointer stays on Ashfield until the train leaves, so its arrival at 06:00 is still ahead of it.
    let expected = booked(&["06:00", "06:05"]);
    assert_eq!(unreached_at(&mut s, "06:30"), expected);
}

#[test]
fn sends_the_scoring_section_when_a_location_falls_due_and_not_every_second() {
    let mut s = pending();
    s.drain_changes();
    let mut sent_at = |time: &str| {
        s.state_mut().time = t(time);
        s.drain_changes().scoring.map(|scoring| scoring.unreached)
    };
    assert_eq!(sent_at("06:20"), Some(booked(&["06:15"])));
    assert_eq!(sent_at("06:20:30"), None);
    assert_eq!(sent_at("06:27").unwrap().count, 3.0);
}

fn bay_session(services: Vec<Service>) -> Session {
    let mut map = line("XPPPP]");
    name_cells(&mut map, &[1, 2, 3, 4], 0, "Bay");
    session_with(&map, timetable(services))
}

/// 1A00 becomes 1A01, which repeats with trains that nothing brings.
///
/// why: only 1A00 has a run, so a count from 1A01 can only come from the takeover record.
fn linked() -> Session {
    let next = vec![
        start_new_service("06:10", "1A00"),
        stop("Bay", "06:15", "06:16"),
        remain_here(),
    ];
    bay_session(vec![
        service(
            "1A00",
            vec![start("06:00", 1, 2), finish_new_service("06:00", "1A01")],
        ),
        Service {
            train: None,
            repeat: TWICE_MORE,
            ..service("1A01", next)
        },
    ])
}

fn taken(reference: &str, repeats: &[i64]) -> Option<Vec<WorkingRef>> {
    let working = |&repeat: &i64| WorkingRef {
        service: reference.to_owned(),
        repeat,
    };
    Some(repeats.iter().map(working).collect())
}

#[test]
fn counts_a_follow_on_service_that_no_train_has_taken_over_repeat_by_repeat() {
    let mut s = linked();
    s.state_mut().runs[0].status = RunStatus::Done;
    // Repeats start at 06:10, 06:20 and 06:30.
    assert_eq!(unreached_at(&mut s, "06:09"), booked(&[]));
    assert_eq!(unreached_at(&mut s, "06:17"), booked(&["06:15"]));
    let all = booked(&["06:15", "06:25", "06:35"]);
    assert_eq!(unreached_at(&mut s, "06:50"), all);

    s.state_mut().taken_over = taken("1A01", &[1]);
    let others = booked(&["06:15", "06:35"]);
    assert_eq!(unreached_at(&mut s, "06:50"), others);
}

#[test]
fn counts_none_from_a_session_that_does_not_say_which_were_taken_over() {
    let mut s = linked();
    s.state_mut().taken_over = None;
    assert_eq!(unreached_at(&mut s, "06:50").count, 0.0);
}

#[test]
fn records_the_repeat_when_a_train_becomes_the_follow_on_service() {
    let mut s = linked();
    s.handle(SimCommand::Run);
    s.advance(60.0);
    assert_eq!(s.state().taken_over, taken("1A01", &[0]));
    // why: the train stays on 1A01, so it is the running path that counts it, and not twice.
    assert_eq!(unreached_at(&mut s, "06:17").count, 0.0);
}

#[test]
fn records_the_portion_of_a_split_and_one_nobody_formed_counts_as_late() {
    let portion = |reference: &str| {
        let split = Action::StartFromSplit(StartFromSplit {
            warning: None,
            time: t("06:00"),
            from_ref: "1A01".to_owned(),
        });
        let actions = vec![split, stop("Bay", "06:15", "06:16"), remain_here()];
        Service {
            train: None,
            ..service(reference, actions)
        }
    };
    let split = Action::FrontSplit(Split {
        warning: None,
        time: t("06:00"),
        new_ref: "2B01".to_owned(),
        mass_percent: None,
        power_percent: None,
    });
    let mut s = bay_session(vec![
        service("1A01", vec![start("06:00", 1, 2), split, remain_here()]),
        portion("2B01"),
        portion("2B02"),
    ]);
    s.handle(SimCommand::Run);
    s.advance(60.0);
    assert_eq!(s.state().taken_over, taken("2B01", &[0]));
    // why: 2B02 is split from nothing, so it never starts.
    assert_eq!(unreached_at(&mut s, "06:17"), booked(&["06:15"]));
}

/// 1A01 in the bay, which follows itself every ten minutes.
fn shuttle(middle: Vec<Action>) -> Session {
    let first = Action::StartNewShuttle(StartNewShuttle {
        warning: None,
        time: t("06:00"),
        rear: cell(1, 0),
        front: cell(2, 0),
        other_ref: "1A01".to_owned(),
    });
    let last = Action::FinishShuttleRemainHere(FinishShuttleRemainHere {
        warning: None,
        time: t("06:10"),
        other_ref: "1A01".to_owned(),
    });
    let actions = [vec![first], middle, vec![last]].concat();
    bay_session(vec![Service {
        repeat: TWICE_MORE,
        ..service("1A01", actions)
    }])
}

#[test]
fn records_each_repeat_of_a_shuttle_as_the_train_takes_it() {
    let mut s = shuttle(Vec::new());
    s.handle(SimCommand::Run);
    s.advance(11.0 * 60.0);
    assert_eq!(s.state().taken_over, taken("1A01", &[1]));
    s.advance(10.0 * 60.0);
    assert_eq!(s.state().taken_over, taken("1A01", &[1, 2]));
}

#[test]
fn counts_the_repeats_of_a_shuttle_that_no_train_has_reached_and_not_its_first() {
    let mut s = shuttle(vec![arrive("Bay", "06:05")]);
    // why: repeat 0 has a run, which is not pending here, so only the later repeats are in question.
    s.state_mut().runs[0].status = RunStatus::Running;
    let later = booked(&["06:15", "06:25"]);
    assert_eq!(unreached_at(&mut s, "06:30"), later);
    s.state_mut().taken_over = taken("1A01", &[1]);
    assert_eq!(unreached_at(&mut s, "06:30"), booked(&["06:25"]));
}
