use rail_core::map::RailMap;
use rail_core::timetable::{Action, Repeat, Service, Timetable};

use crate::context::testing::state_drawing;
use crate::disruptions::DisruptionLevel;
use crate::engine::EngineOptions;
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{Session, line, name_cells, service, session_with, t, timetable};
use crate::random::random_below;
use crate::types::{RandomState, RunState, SimCommand, TrainId};

/// why: what a delay is drawn from, so a test names the draws it needs.
const DRAWS: f64 = 10_000.0;
const TRAIN: TrainId = TrainId(1);

fn railway() -> RailMap {
    let mut map = line("X-P-P-X");
    name_cells(&mut map, &[2], 0, "Ashfield");
    name_cells(&mut map, &[4], 0, "Barton");
    map
}

fn through() -> Vec<Action> {
    vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:01", "06:02"),
        stop("Barton", "06:03", "06:04"),
        finish_exit("06:05", 6),
    ]
}

fn running(services: Vec<Service>, mode: DisruptionLevel, draws: &[f64]) -> Session {
    let mut s = session_with(&railway(), timetable(services));
    let draws: Vec<(f64, f64)> = draws.iter().map(|&value| (value, DRAWS)).collect();
    s.state_mut().random = state_drawing(&draws);
    s.handle(SimCommand::SetDelayMode { mode });
    s.handle(SimCommand::Run);
    s
}

/// Runs on for `seconds`, closing each message as it comes.
fn run_on(s: &mut Session, seconds: f64) {
    let end = s.state().time + seconds;
    while s.state().time < end - 0.01 {
        let left = end - s.state().time;
        s.advance(left);
        close_all(s);
    }
}

fn after_draws(mut state: RandomState, count: usize) -> RandomState {
    for _ in 0..count {
        random_below(&mut state, DRAWS);
    }
    state
}

#[test]
fn hold_the_train_and_the_clock_and_show_on_the_train() {
    let services = vec![service("1A01", through())];
    let mut s = running(services, DisruptionLevel::Moderate, &[300.0]);
    s.advance(600.0);
    let working = &s.train(TRAIN).working;
    assert!((s.state().time - working.arrived_at.unwrap() - 0.1).abs() < 0.005);
    let mins = ((working.release_at.unwrap() - t("06:02")) / 60.0).floor();
    assert!(mins > 0.0);
    let view = s.view();
    let text = format!("1A01 delayed at Ashfield by {mins}");
    assert!(view.message.unwrap().text.contains(&text));
    assert_eq!(view.trains.len(), 1);
    assert_eq!(view.trains[0].random_delay_mins, Some(mins));
    assert_eq!(view.counters.random_delay_mins, 0.0);
    assert_eq!(view.disruptions.delays, DisruptionLevel::Moderate);
}

#[test]
fn are_drawn_once_a_stop_and_never_by_looking_at_the_actions_due() {
    let services = vec![service("1A01", through())];
    let mut s = running(services, DisruptionLevel::Major, &[0.0, 0.0]);
    let before = s.state().random;
    for _ in 0..400 {
        s.advance(1.0);
        s.view();
    }
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().random, after_draws(before, 2));
}

#[test]
fn are_drawn_once_a_stop_when_control_is_taken_and_given_back() {
    let services = vec![service("1A01", through())];
    let mut s = running(services, DisruptionLevel::Moderate, &[300.0]);
    let random = s.state().random;
    run_on(&mut s, 60.0);
    let release_at = s.train(TRAIN).working.release_at;
    assert!(release_at.is_some());
    assert!(s.handle(SimCommand::TakeControl { train_id: TRAIN }).ok);
    run_on(&mut s, 10.0);
    assert!(
        s.handle(SimCommand::RestoreTimetable { train_id: TRAIN })
            .ok
    );
    run_on(&mut s, 10.0);
    assert_eq!(s.train(TRAIN).working.release_at, release_at);
    assert_eq!(s.state().random, after_draws(random, 1));
}

#[test]
fn carry_to_the_next_stop_less_its_stand_and_are_counted_at_both() {
    // why: no time booked at Barton or on the way, so none of the delay is made up.
    let actions = vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:01", "06:02"),
        stop("Barton", "06:02", "06:02"),
        finish_exit("06:05", 6),
    ];
    let services = vec![service("1A01", actions)];
    let mut s = running(services, DisruptionLevel::Major, &[1.0]);
    run_on(&mut s, 60.0);
    let had = s.train(TRAIN).delay_s;
    assert!(had > 40.0 * 60.0);
    let mut last = had;
    for _ in 0..3600 {
        run_on(&mut s, 1.0);
        if let Some(train) = s.state().trains.find(TRAIN) {
            last = train.delay_s;
        }
    }
    assert!(s.state().trains.is_empty());
    assert_eq!(last, had - 30.0);
    let counters = &s.state().counters;
    assert_eq!(counters.late_deps, 2.0);
    assert!((counters.random_delay_mins * 60.0 - (had + had - 30.0)).abs() < 0.005);
}

#[test]
fn go_with_the_train_into_its_next_service() {
    let first = service(
        "1A01",
        vec![
            start("06:00", 0, 1),
            stop("Ashfield", "06:01", "06:02"),
            arrive("Barton", "06:03"),
            finish_new_service("06:04", "2B01"),
        ],
    );
    let next = vec![
        start_new_service("06:04", "1A01"),
        depart("Barton", "06:05"),
        finish_exit("06:05", 6),
    ];
    let next = Service {
        train: None,
        ..service("2B01", next)
    };
    let mut s = running(vec![first, next], DisruptionLevel::Major, &[1.0]);
    run_on(&mut s, 60.0);
    let had = s.train(TRAIN).delay_s;
    assert!(had > 0.0);
    while s.train(TRAIN).headcode == "1A01" {
        run_on(&mut s, 1.0);
    }
    assert_eq!(s.train(TRAIN).headcode, "2B01");
    run_on(&mut s, 1.0);
    // why: the slack booked at Barton makes some of it up, and the rest is still this train's.
    let train = s.train(TRAIN);
    let delay = train.delay_s;
    let late = train.working.release_at.unwrap() - t("06:05");
    assert_eq!(delay, rail_core::js::round(late));
    assert!(delay > 40.0 * 60.0);
    assert!(delay < had);
    run_on(&mut s, 600.0);
    let counters = &s.state().counters;
    assert_eq!(counters.late_deps, 2.0);
    assert!((counters.random_delay_mins * 60.0 - (had + delay)).abs() < 0.005);
}

#[test]
fn are_not_drawn_where_a_train_starts_or_has_no_booked_departure() {
    let actions = vec![
        start("06:00", 1, 2),
        depart("Ashfield", "06:02"),
        arrive("Barton", "06:03"),
        finish_exit("06:05", 6),
    ];
    let services = vec![service("1A01", actions)];
    let mut s = running(services, DisruptionLevel::Major, &[]);
    let random = s.state().random;
    run_on(&mut s, 600.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().random, random);
}

#[test]
fn draw_nothing_while_the_setting_is_off() {
    let services = vec![service("1A01", through())];
    let mut s = running(services, DisruptionLevel::None, &[]);
    let random = s.state().random;
    run_on(&mut s, 600.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().random, random);
}

#[test]
fn play_on_the_same_from_a_save() {
    let repeating = Service {
        repeat: Some(Repeat {
            interval_minutes: 10.0,
            headcode_increment: 1,
            count: 20,
        }),
        ..service("1A01", through())
    };
    let timetable: Timetable = timetable(vec![repeating]);
    let map = railway();
    let mut straight = running(timetable.services.clone(), DisruptionLevel::Major, &[]);
    while straight.state().last_delay_at.is_none() {
        straight.advance(1.0);
    }
    for _ in 0..3 {
        let mut resumed = Session::new(EngineOptions {
            snapshot: Some(saved(&straight)),
            ..EngineOptions::new(&map, timetable.clone())
        });
        resumed.state_mut().run = RunState::Running;
        run_on(&mut straight, 3000.0);
        run_on(&mut resumed, 3000.0);
        assert_eq!(resumed.snapshot(), straight.snapshot());
    }
    assert!(straight.state().counters.random_delay_mins > 5.0);
}
