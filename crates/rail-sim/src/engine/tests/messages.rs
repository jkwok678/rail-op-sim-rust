//! Message boxes that stop the clock, and the seed of a session.

use serde_json::json;

use super::train_failures::{LONG, failing};
use crate::clock::SIM_DT;
use crate::engine::EngineOptions;
use crate::fixtures::*;
use crate::graph::node_at;
use crate::snapshot::parse_engine_snapshot;
use crate::types::SimCommand::*;
use crate::types::{Failure, SimMessage};

const START: f64 = 21_600.0;
const REPAIRED: &str =
    "Temporary Speed Restriction at (1, 0) lifted, track restored to full working order.";

/// A running session in which one message comes, from a repair, after some seconds.
fn told_after(seconds: f64) -> Session {
    let mut s = session(&line("X--X"));
    let node = node_at(s.graph(), cell(1, 0)).unwrap();
    s.state_mut().failures.push(Failure {
        node,
        failed_at: START,
        repair_at: START + seconds - SIM_DT / 2.0,
    });
    s.order(Run);
    s
}

fn message(id: i64) -> SimMessage {
    SimMessage {
        id,
        text: REPAIRED.to_owned(),
    }
}

#[track_caller]
fn assert_clock(s: &Session, after: f64) {
    let since = s.state().time - START;
    assert!((since - after).abs() < 0.005, "{since}");
}

#[test]
fn a_message_holds_the_clock_on_its_step_until_it_is_closed() {
    let mut s = told_after(2.0);
    s.advance(10.0);
    assert_clock(&s, 2.0);
    assert_eq!(s.state().carry, 0.0);
    s.advance(10.0);
    assert_clock(&s, 2.0);
    assert_eq!(s.view().run, crate::types::RunState::Running);
    assert_eq!(s.view().message, Some(message(1)));
    s.order(Acknowledge { id: 1 });
    assert_eq!(s.view().message, None);
    s.advance(1.0);
    assert_clock(&s, 3.0);
}

#[test]
fn a_message_stops_on_the_same_step_however_the_time_is_split() {
    let end = |parts: &[f64]| {
        let mut s = told_after(2.0);
        for &seconds in parts {
            s.advance(seconds);
        }
        s.snapshot()
    };
    assert_eq!(end(&[3.0]), end(&[1.95, 1.05]));
}

#[test]
fn messages_are_shown_one_after_the_other() {
    let mut s = failing(&line(LONG), Vec::new());
    s.add_train(cell(1, 0), cell(2, 0));
    s.add_train(cell(5, 0), cell(6, 0));
    s.state_mut().train_failure_hours = 1.0;
    s.advance(5.0);
    let shown = |s: &Session| s.view().message.unwrap().text;
    let failed = "1A01 has suffered an onboard power failure at";
    assert_eq!(shown(&s), format!("{failed} (2, 0)"));
    s.order(Acknowledge { id: 1 });
    s.refused(Acknowledge { id: 1 }, "That message is already closed.");
    assert_eq!(shown(&s), format!("{failed} (6, 0)"));
}

#[test]
fn every_other_command_is_refused_until_a_message_is_closed() {
    let mut s = told_after(1.0);
    s.advance(5.0);
    let before = s.snapshot();
    for command in [Pause, SetSpeed { speed: 4.0 }, SetAllAutoRoutes] {
        s.refused(command, "Close the message first.");
    }
    assert_eq!(s.snapshot(), before);
}

#[test]
fn a_message_is_still_there_when_a_saved_session_is_opened() {
    let mut s = told_after(1.0);
    s.advance(5.0);
    let saved = json!(s.snapshot()).to_string();
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
    let resumed = Session::new(EngineOptions {
        snapshot: Some(parse_engine_snapshot(saved).unwrap()),
        ..EngineOptions::new(&line("X--X"), timetable(Vec::new()))
    });
    assert_eq!(resumed.view().message, Some(message(1)));
}

fn seeded(seed: u32) -> Session {
    Session::new(EngineOptions {
        seed,
        ..EngineOptions::new(&line("X--X"), timetable(Vec::new()))
    })
}

#[test]
fn the_seed_sets_the_random_state_and_nothing_draws_with_everything_off() {
    let mut s = seeded(5);
    assert_ne!(s.state().random, seeded(6).state().random);
    s.order(Run);
    s.advance(600.0);
    assert_eq!(s.state().random, seeded(5).state().random);
}

#[test]
fn the_seed_is_ignored_by_a_resumed_session() {
    let snapshot = seeded(5).snapshot();
    let random = snapshot.state.random;
    let resumed = Session::new(EngineOptions {
        snapshot: Some(snapshot),
        seed: 6,
        ..EngineOptions::new(&line("X--X"), timetable(Vec::new()))
    });
    assert_eq!(resumed.state().random, random);
}
