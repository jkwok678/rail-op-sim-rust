use rail_core::map::RailMap;
use rail_core::timetable::{Action, Pass, Service, Timetable};

use crate::engine::{Engine, EngineOptions};
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{
    Session, cell, line, name_cells, service, session, session_with, t, timetable,
};
use crate::types::{CommandResult, SimCommand, TrainId, TrainStatus};

const TRAIN: TrainId = TrainId(1);

/// A session in which 1A01 has arrived at Ashfield very late.
fn late_at_ashfield() -> (RailMap, Timetable, Session) {
    let mut map = line("X--P--P--X");
    name_cells(&mut map, &[3], 0, "Ashfield");
    let actions = vec![
        start("06:00", 0, 1),
        arrive("Ashfield", "05:50"),
        finish_exit("06:30", 9),
    ];
    let timetable = timetable(vec![service("1A01", actions)]);
    let mut s = session_with(&map, timetable.clone());
    s.handle(SimCommand::Run);
    s.advance(120.0);
    (map, timetable, s)
}

#[test]
fn the_greatest_lateness_is_in_the_view_and_survives_a_resume() {
    let (map, timetable, s) = late_at_ashfield();
    let found = s.view().scoring.max_lateness;
    assert!(found.mins >= 10.0);
    let line = found.line.clone().unwrap();
    let said = format!("1A01 arrived at Ashfield {} minutes late", found.mins);
    assert!(line.ends_with(&said), "{line}");
    assert_eq!(s.state().counters.tot_late_arr_mins, found.mins);

    let resumed = Engine::new(EngineOptions {
        snapshot: Some(s.snapshot()),
        ..EngineOptions::new(&map, timetable)
    });
    assert_eq!(resumed.unwrap().view().scoring.max_lateness, found);
}

#[test]
fn a_saved_session_keeps_the_greatest_lateness_of_lines_cut_from_the_log() {
    let (map, timetable, s) = late_at_ashfield();
    let found = s.view().scoring.max_lateness;
    assert!(found.mins > 0.0);
    let mut cut = saved(&s);
    let before = cut.log.len();
    cut.log.retain(|line| !line.text.ends_with("minutes late"));
    assert!(cut.log.len() < before);
    let resumed = Engine::new(EngineOptions {
        snapshot: Some(cut),
        ..EngineOptions::new(&map, timetable)
    })
    .unwrap();
    assert_eq!(resumed.view().scoring.max_lateness, found);
    assert_eq!(resumed.snapshot().max_lateness, found);
}

#[test]
fn sends_a_crossing_still_down_by_when_it_went_down() {
    let mut s = session(&line("X>-L-X"));
    s.handle(SimCommand::Run);
    s.handle(SimCommand::ToggleCrossing { at: cell(3, 0) });
    s.advance(40.0);
    let down = s.view().scoring.crossings_down_since;
    assert_eq!(down.len(), 1);
    assert!(down[0] > t("06:00"));
    assert!(down[0] <= s.state().time);
}

/// A running session whose first train stands at its first stop.
fn standing(map: &RailMap, services: Vec<Service>) -> Session {
    let mut s = session_with(map, timetable(services));
    s.handle(SimCommand::Run);
    s.advance(1.0);
    assert_eq!(s.train(TRAIN).status, TrainStatus::Dwelling);
    s
}

/// 1A01 stands at Ashfield with Barton, a pass, a turn and Dunmore ahead.
fn standing_at_ashfield() -> Session {
    let mut map = line("X--P--P--P--P--X");
    for (gx, name) in [
        (3, "Ashfield"),
        (6, "Barton"),
        (9, "Cobham"),
        (12, "Dunmore"),
    ] {
        name_cells(&mut map, &[gx], 0, name);
    }
    let pass = Action::Pass(Pass {
        warning: None,
        time: t("06:38"),
        location: "Cobham".to_owned(),
    });
    let actions = vec![
        start("06:00", 2, 3),
        stop("Ashfield", "06:00", "06:30"),
        arrive("Barton", "06:35"),
        pass,
        change_direction("06:39"),
        arrive("Dunmore", "06:45"),
        finish_exit("06:50", 15),
    ];
    let s = standing(&map, vec![service("1A01", actions)]);
    assert_eq!(s.state().counters.skipped_events, 0.0);
    s
}

fn skip(s: &mut Session, to_index: i64) -> CommandResult {
    s.handle(SimCommand::SkipActions {
        train_id: TRAIN,
        to_index,
    })
}

#[test]
fn counts_only_the_stops_skipped_that_were_not_yet_reached() {
    let mut s = standing_at_ashfield();
    assert_eq!(skip(&mut s, 5), CommandResult::done());
    // Barton only: Ashfield is arrived, and the pass and reversal are not counted.
    assert_eq!(s.state().counters.skipped_events, 1.0);
}

#[test]
fn skips_add_up_and_a_refused_one_counts_nothing() {
    let mut s = standing_at_ashfield();
    assert!(!skip(&mut s, 9).ok);
    assert_eq!(s.state().counters.skipped_events, 0.0);
    skip(&mut s, 2);
    skip(&mut s, 5);
    assert_eq!(s.state().counters.skipped_events, 1.0);
}

#[test]
fn counts_what_is_passed_over_when_a_train_becomes_its_follow_on_service_early() {
    let mut map = line("X--P--P--X");
    name_cells(&mut map, &[3], 0, "Ashfield");
    name_cells(&mut map, &[6], 0, "Barton");
    let first = vec![
        start("06:00", 2, 3),
        stop("Ashfield", "06:00", "06:02"),
        stop("Barton", "06:05", "06:06"),
        change_direction("06:07"),
        finish_new_service("06:10", "2B99"),
    ];
    let next = vec![
        start_new_service("06:10", "1A01"),
        arrive("Barton", "06:09"),
        stop("Ashfield", "06:10", "06:11"),
        finish_exit("06:15", 0),
    ];
    let mut s = standing(&map, vec![service("1A01", first), service("2B99", next)]);
    let become_next = SimCommand::BecomeNewService { train_id: TRAIN };
    assert_eq!(s.handle(become_next), CommandResult::done());
    // 1A01 from its stop at Ashfield: Ashfield and Barton, which RailOS counts as the pointer
    // stands on the first; the reversal is not counted. 2B99 before Ashfield: Barton.
    assert_eq!(s.state().counters.skipped_events, 3.0);
}
