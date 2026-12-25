//! Timetables that cannot be worked as written, and joins whose other train is not there.

use rail_core::map::RailMap;
use rail_core::timetable::Action;

use crate::fixtures::actions::*;
use crate::fixtures::cell;
use crate::fixtures::play::*;
use crate::fixtures::service;
use crate::types::{CommandResult, RunStatus, SimCommand, TrainStatus};

fn bay() -> RailMap {
    named_line("XPPPP]", &[(&[1, 2, 3, 4], "Bay")])
}

#[test]
fn a_train_with_nowhere_to_stand_is_dropped() {
    let services = vec![service("1A01", vec![start("06:00", 1, 4), remain_here()])];
    let (s, log) = run_log(&line_of_two_stations(), services, 10.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().runs[0].status, RunStatus::Done);
    assert_eq!(log.len(), 1);
    assert!(log[0].contains("1A01 cannot be placed at its start position."));
}

fn line_of_two_stations() -> RailMap {
    named_line("X-P-P-X", &[(&[2], "Ashfield"), (&[4], "Barton")])
}

#[test]
fn a_train_whose_next_service_is_missing_is_held_with_one_warning() {
    let actions = vec![start("06:00", 1, 2), finish_new_service("06:01", "9Z99")];
    let (s, log) = run_log(&bay(), vec![service("1A01", actions)], 300.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    assert_eq!(saying(&log, "1A01 is held").len(), 1);
}

#[test]
fn a_train_stays_whole_when_the_service_it_splits_into_is_missing() {
    let split_off = Action::FrontSplit(split("06:00", "9Z99"));
    let actions = vec![start("06:00", 1, 2), split_off, remain_here()];
    let (s, log) = run_log(&bay(), vec![service("1A01", actions)], 300.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    assert_eq!(s.train(s.headed("1A01")).length_m, 200.0);
    let refused = "1A01 failed to split - no service 9Z99";
    assert_eq!(saying(&log, refused).len(), 1);
}

#[test]
fn a_join_whose_other_train_is_missing_is_warned_of_once() {
    let waiting = vec![
        start("06:00", 1, 2),
        joined_by("06:00", "1B01"),
        remain_here(),
    ];
    let joining = vec![start("06:00", 1, 2), finish_join("06:00", "1A01")];
    let cases = [
        ("1A01", waiting, "1A01 waiting to be joined by 1B01 at Bay"),
        ("1B01", joining, "1B01 waiting to join 1A01 at Bay"),
    ];
    for (reference, actions, warning) in cases {
        let (s, log) = run_log(&bay(), vec![service(reference, actions)], 300.0);
        assert_eq!(s.state().trains.len(), 1);
        assert_eq!(saying(&log, warning).len(), 1, "{log:?}");
    }
}

#[test]
fn a_train_the_signaller_drives_up_and_hands_back_is_joined() {
    let map = named_line("X--PPPP]", &[(&[3, 4, 5, 6], "Bay")]);
    let waiting = vec![
        start("06:00", 5, 6),
        joined_by("06:00", "1B01"),
        remain_here(),
    ];
    let joining = vec![start("06:00", 0, 1), finish_join("06:00", "1A01")];
    let services = vec![service("1A01", waiting), service("1B01", joining)];
    let mut s = running_with(&map, services);
    s.advance(1.0);
    let id = s.headed("1B01");
    s.handle(SimCommand::TakeControl { train_id: id });
    s.handle(SimCommand::MoveForwards { train_id: id });
    s.advance(180.0);
    assert_eq!(s.train(id).speed, 0.0);
    assert_eq!(s.front_cell(id), cell(4, 0));

    let restored = s.handle(SimCommand::RestoreTimetable { train_id: id });
    assert_eq!(restored, CommandResult::done());
    assert_eq!(s.train(id).status, TrainStatus::Dwelling);
    assert_eq!(s.train(id).working.at.as_deref(), Some("Bay"));
    s.advance(60.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    assert_eq!(s.train(s.headed("1A01")).length_m, 400.0);
    assert_eq!(s.state().counters.crashed_trains, 0.0);
}
