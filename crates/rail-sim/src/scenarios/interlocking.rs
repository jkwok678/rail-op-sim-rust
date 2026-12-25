//! The interlocking rules, held against random play.

use std::cell::Cell as Counter;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use rail_core::timetable::Cell;

use super::harness::{Harness, run_scenario};
use super::operations::{LockAhead, Op, Scenario, TrainOrder, Working, failing_scenario, scenario};
use super::railways::{Entry, LINKED_LINE, SIGNALLED_LOOP, SIGNALS_IN_A_ROW};
use super::{cases, samples};
use crate::fixtures::{cell, line, session_with, t, timetable};
use crate::types::{RouteKind, SimCommand, TrainStatus};

fn play(scenario: &Scenario, safe: bool, seed: Option<u32>) -> Result<(), TestCaseError> {
    let played = run_scenario(scenario, safe, seed);
    played.map(drop).map_err(TestCaseError::fail)
}

proptest! {
    #![proptest_config(cases(1000))]

    #[test]
    fn signalling_commands_cause_no_spad_or_crash(scenario in scenario(true)) {
        play(&scenario, true, None)?;
    }

    #[test]
    fn the_rules_hold_under_every_command(scenario in scenario(false)) {
        play(&scenario, false, None)?;
    }
}

proptest! {
    #![proptest_config(cases(500))]

    #[test]
    fn failures_cause_no_spad_or_crash((scenario, seed) in failing_scenario(true)) {
        play(&scenario, true, Some(seed))?;
    }

    #[test]
    fn the_rules_hold_under_every_command_with_failures((scenario, seed) in failing_scenario(false)) {
        play(&scenario, false, Some(seed))?;
    }
}

fn set_route(from: Cell, to: Cell, kind: RouteKind) -> Op {
    let via = Vec::new();
    Op::Command(SimCommand::SetRoute {
        from,
        to,
        kind,
        via,
    })
}

fn set_auto(from: i32, to: i32) -> Op {
    set_route(cell(from, 0), cell(to, 0), RouteKind::Auto)
}

/// why: random play seldom gets trains past several signals, so here they follow each other along automatic ones.
#[test]
fn signals_that_fail_in_front_of_following_trains_cause_no_spad() {
    let config = ProptestConfig {
        source_file: Some(file!()),
        ..cases(100)
    };
    let tries = config.cases;
    let failed_under_train = Counter::new(0);
    let play = (0..=0xffff_u32, 15..=60_u8, 15..=60_u8);
    let result = TestRunner::new(config).run(&play, |(seed, first, second)| {
        let (first, second) = (f64::from(first), f64::from(second));
        let working = |after: f64| Working {
            enters: t("06:00") + after,
            leaves: t("06:10"),
            at: entry(cell(0, 0), cell(1, 0)),
            exits: vec![cell(13, 0)],
        };
        let wait = |steps| Op::Advance { steps };
        // why: a route that fails to set is tried again, so trains do get going.
        let round = [
            set_auto(5, 13),
            wait(6),
            set_auto(3, 5),
            wait(6),
            set_auto(1, 3),
            wait(600),
        ];
        let scenario = Scenario {
            railway: SIGNALS_IN_A_ROW,
            workings: [0.0, first, first + second].map(working).to_vec(),
            placed: Vec::new(),
            running: true,
            ops: [&round[..]; 3].concat(),
        };
        let played = run_scenario(&scenario, true, Some(seed)).map_err(TestCaseError::fail)?;
        failed_under_train.set(failed_under_train.get() + played.signals_failed_under_train);
        prop_assert!(!played.disrupted);
        prop_assert_eq!(played.engine.state().counters.spads, 0.0);
        Ok(())
    });
    result.unwrap_or_else(|error| panic!("{error}"));
    assert!(failed_under_train.get() > tries as usize / 5);
}

fn count(played: &[Harness], reached: impl Fn(&Harness) -> bool) -> usize {
    played.iter().filter(|played| reached(played)).count()
}

#[test]
fn play_reaches_failures_and_goes_on_after_them() {
    let played: Vec<Harness> = samples(&failing_scenario(false), 100)
        .iter()
        .map(|(scenario, seed)| run_scenario(scenario, false, Some(*seed)).unwrap())
        .collect();
    assert!(count(&played, |p| p.failures > 0) > 15);
    assert!(count(&played, |p| p.steps_after_failure > 100) > 15);
    assert!(count(&played, |p| p.signals_failed_by_route > 0) > 6);
}

fn play_samples(safe: bool) -> Vec<Harness> {
    samples(&scenario(safe), 200)
        .iter()
        .map(|scenario| run_scenario(scenario, safe, None).unwrap())
        .collect()
}

#[test]
fn play_reaches_crossings_lowered_by_hand() {
    assert!(count(&play_samples(false), |p| p.hand_lowered) > 5);
}

/// why: a run stops proving anything once it is excused, so most must never be.
#[test]
fn play_mostly_keeps_signalled_trains_out_of_trouble() {
    assert!(count(&play_samples(true), |p| p.disrupted) < 40);
}

const fn entry(rear: Cell, front: Cell) -> Entry {
    Entry { rear, front }
}

fn working(enters: &str, rear: Cell, front: Cell, exit: Cell) -> Working {
    Working {
        enters: t(enters),
        leaves: t(enters) + 600.0,
        at: entry(rear, front),
        exits: vec![exit],
    }
}

fn statuses(played: &Harness) -> Vec<TrainStatus> {
    let trains = &played.engine.state().trains;
    trains.iter().map(|train| train.status).collect()
}

/// why: entry used to check only for trains, so this service landed on the route and dropped signal 4 in front of 1A01.
#[test]
fn a_train_due_to_enter_is_held_while_a_route_is_set_toward_its_exit() {
    let run = |enters, rear, front| working(enters, cell(rear, 0), cell(front, 0), cell(10, 0));
    let services = vec![
        run("06:00", 10, 9).service("1A01"),
        run("06:01", 0, 1).service("1A02"),
    ];
    let mut s = session_with(&line("X->-<L>-<-X"), timetable(services));
    s.handle(SimCommand::Run);
    s.handle(SimCommand::SetRoute {
        from: cell(8, 0),
        to: cell(0, 0),
        kind: RouteKind::Unrestricted,
        via: Vec::new(),
    });
    s.advance(70.0);
    assert_eq!(s.state().counters.spads, 0.0);
    let headcodes: Vec<&str> = s.state().trains.iter().map(|t| &*t.headcode).collect();
    assert_eq!(headcodes, ["1A01"]);
}

/// why: 1A01 runs against the signals into the route set for 1A02, which
/// cancels it as RailOS does, and 1A02 is too close to stop at the signal that
/// drops in front of it. That SPAD is the railway's rule, not a fault.
#[test]
fn a_train_cut_off_by_another_entering_its_route_from_the_wrong_end_may_pass_the_red_signal() {
    let exit = cell(4, 3);
    let scenario = Scenario {
        railway: LINKED_LINE,
        workings: vec![
            working("06:02", exit, cell(3, 3), exit),
            working("06:05", cell(0, 0), cell(1, 0), exit),
        ],
        placed: Vec::new(),
        running: true,
        ops: vec![
            Op::Advance { steps: 985 },
            set_route(cell(2, 3), exit, RouteKind::Auto),
            Op::Advance { steps: 1947 },
            set_route(cell(0, 0), cell(2, 3), RouteKind::Auto),
            Op::Command(SimCommand::CancelRoute {
                at: cell(2, 3),
                lock: false,
            }),
            Op::Advance { steps: 284 },
        ],
    };
    let played = run_scenario(&scenario, true, None).unwrap();
    assert_eq!(played.engine.state().counters.spads, 1.0);
}

fn on_the_loop(placed: [Entry; 2], ops: Vec<Op>) -> Scenario {
    Scenario {
        railway: SIGNALLED_LOOP,
        workings: Vec::new(),
        placed: placed.to_vec(),
        running: true,
        ops,
    }
}

#[test]
fn a_train_no_signal_let_on_meets_a_signalled_one_head_on_at_the_points() {
    let placed = [entry(cell(6, 0), cell(5, 0)), entry(cell(0, 0), cell(1, 0))];
    let ops = vec![
        set_route(cell(1, 0), cell(4, 1), RouteKind::Auto),
        Op::Advance { steps: 211 },
    ];
    let played = run_scenario(&on_the_loop(placed, ops), true, None).unwrap();
    assert_eq!(statuses(&played), [TrainStatus::Crashed; 2]);
    assert!(played.disrupted);
}

/// why: the derailment used to be dealt with after the crash and hide it, so the wreck counted as one train on track another held.
#[test]
fn a_train_derails_in_the_same_step_as_another_runs_into_it() {
    let placed = [entry(cell(5, 0), cell(4, 0)), entry(cell(4, 1), cell(3, 1))];
    let lock_ahead = Op::LockAhead(LockAhead {
        pick: 0,
        to: cell(0, 0),
        kind: RouteKind::Auto,
    });
    let played = run_scenario(&on_the_loop(placed, vec![lock_ahead]), false, None).unwrap();
    assert_eq!(statuses(&played), [TrainStatus::Crashed; 2]);
}

/// why: it had not gone through the points, so turning round on them is no derailment. The rules once took it for one.
#[test]
fn a_train_stopped_on_points_set_against_it_may_turn_round_and_leave() {
    let order = |order| Op::Train { order, pick: 0 };
    let ops = vec![
        order(TrainOrder::TakeControl),
        order(TrainOrder::ChangeDirection),
        order(TrainOrder::StepForward),
        Op::Advance { steps: 600 },
        order(TrainOrder::ChangeDirection),
        order(TrainOrder::StepForward),
        Op::Advance { steps: 600 },
    ];
    let scenario = Scenario {
        placed: vec![entry(cell(3, 1), cell(4, 1))],
        ..on_the_loop([entry(cell(3, 1), cell(4, 1)); 2], ops)
    };
    let played = run_scenario(&scenario, false, None).unwrap();
    let state = played.engine.state();
    assert_eq!(state.counters.derailments, 0.0);
    let front = state.trains.iter().next().unwrap().segs.last().unwrap();
    assert_ne!(played.engine.graph()[front.node].cell, cell(2, 0));
}

/// why: no signal stands between them, so the one behind runs into the other's tail. The rules once blamed the train ahead, as it came into its next cell in the same step.
#[test]
fn a_train_run_into_from_behind_is_not_at_fault() {
    let scenario = Scenario {
        railway: LINKED_LINE,
        workings: Vec::new(),
        placed: vec![entry(cell(2, 0), cell(3, 0)), entry(cell(0, 3), cell(1, 3))],
        running: true,
        ops: vec![
            Op::Command(SimCommand::SetAllAutoRoutes),
            Op::Advance { steps: 200 },
        ],
    };
    let played = run_scenario(&scenario, true, None).unwrap();
    assert_eq!(statuses(&played), [TrainStatus::Crashed; 2]);
    assert!(played.disrupted);
}
