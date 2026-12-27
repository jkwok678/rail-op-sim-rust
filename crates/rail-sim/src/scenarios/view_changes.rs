//! What a view leaves out must be what has not changed.

use proptest::collection::vec;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::cases;
use super::command_logs::{Session, Step, log, play, same, set_route};
use crate::disruptions::{FailureKind, RepairBand};
use crate::engine::Engine;
use crate::fixtures::cell;
use crate::graph::node_at;
use crate::types::{Failure, RouteKind, SimCommand};
use crate::view::apply_view_changes;
use crate::view_types::{FailureView, SimViewChanges};

const MOVING: [&str; 6] = ["counters", "message", "run", "speed", "time", "trains"];

proptest! {
    #![proptest_config(cases(2000))]

    #[test]
    fn changes_laid_over_the_first_view_give_the_view_at_every_step(
        log in log(),
        // why: a send can cover several steps, so not every step is followed by one.
        sends in vec(any::<bool>(), 40),
    ) {
        let mut engine = log.session.engine();
        let mut view = engine.view();
        let last = log.steps.len().saturating_sub(1);
        for (i, step) in log.steps.iter().enumerate() {
            play(&mut engine, std::slice::from_ref(step));
            if sends[i] || i == last {
                apply_view_changes(&mut view, engine.drain_changes());
                same("view", &view, &engine.view())?;
            }
        }
    }
}

fn sections(changes: &SimViewChanges) -> Vec<String> {
    let Value::Object(sections) = json!(changes) else {
        unreachable!("changes are written as an object");
    };
    let mut names: Vec<String> = sections.keys().cloned().collect();
    names.sort();
    names
}

fn sent(engine: &mut Engine) -> Vec<String> {
    sections(&engine.drain_changes())
}

#[test]
fn sends_only_what_moves_while_nothing_else_changes() {
    let mut engine = Session::TwoWayLine.engine();
    assert_eq!(sent(&mut engine), MOVING);
    engine.handle(SimCommand::SetSpeed { speed: 4.0 });
    engine.handle(SimCommand::Pause);
    assert_eq!(sent(&mut engine), MOVING);
}

#[test]
fn sends_a_thrown_set_of_points_once() {
    let mut engine = Session::SignalledLoop.engine();
    let at = engine.view().points[0];
    let at = cell(at.gx, at.gy);
    engine.handle(SimCommand::TogglePoints { at });
    assert!(engine.drain_changes().points.is_some());
    assert!(engine.drain_changes().points.is_none());
}

#[test]
fn sends_failed_points_again_only_when_the_repair_time_reads_differently() {
    let mut engine = Session::SignalledLoop.engine();
    let at = engine.view().points[0];
    let time = engine.state().time;
    let node = node_at(engine.graph(), cell(at.gx, at.gy)).unwrap();
    engine.state_mut().failures.push(Failure {
        node,
        failed_at: time,
        repair_at: time + 20.0 * 60.0,
    });
    engine.handle(SimCommand::Run);
    let mut seen = Vec::new();
    for _ in 0..=20 * 60 {
        seen.extend(engine.drain_changes().failures);
        engine.advance(1.0);
    }
    seen.push(engine.drain_changes().failures.unwrap());
    let failed = |repair| {
        vec![FailureView {
            gx: at.gx,
            gy: at.gy,
            kind: FailureKind::Points,
            repair,
        }]
    };
    let expected = [
        failed(RepairBand::Unknown),
        failed(RepairBand::UnderHalfHour),
        failed(RepairBand::UnderTenMinutes),
        Vec::new(),
    ];
    assert_eq!(seen, expected);
}

#[test]
fn sends_a_route_set_in_place_of_another_of_the_same_length() {
    let mut engine = Session::SignalledLoop.engine();
    play(&mut engine, &[set_route(1, 3, RouteKind::Preferred)]);
    let mut view = engine.view();
    apply_view_changes(&mut view, engine.drain_changes());
    let cancel = SimCommand::CancelRoute {
        at: cell(1, 0),
        lock: false,
    };
    let again = set_route(1, 3, RouteKind::Unrestricted);
    play(&mut engine, &[Step::Command(cancel), again]);
    apply_view_changes(&mut view, engine.drain_changes());
    let kinds: Vec<RouteKind> = view.routes.iter().map(|route| route.kind).collect();
    assert_eq!(kinds, [RouteKind::Unrestricted]);
    assert_eq!(view, engine.view());
}

#[test]
fn sends_a_route_that_starts_setting_once_another_has_set() {
    let mut engine = Session::TwoWayLine.engine();
    engine.handle(SimCommand::Run);
    play(&mut engine, &[set_route(12, 9, RouteKind::Preferred)]);
    let mut view = engine.view();
    apply_view_changes(&mut view, engine.drain_changes());
    let setting = view.pending_route.clone().unwrap();
    let next = [Step::Advance(3.0), set_route(1, 5, RouteKind::Preferred)];
    play(&mut engine, &next);
    apply_view_changes(&mut view, engine.drain_changes());
    let pending = view.pending_route.clone().unwrap();
    assert_eq!(pending.kind, setting.kind);
    assert_ne!(pending, setting);
    assert_eq!(view, engine.view());
}

/// Plays `steps`, then runs on a second at a time and gives what was sent after each.
///
/// why: each section's own change is then seen apart from the rest.
fn sent_each_second(steps: &[Step], seconds: usize) -> Vec<SimViewChanges> {
    let mut engine = Session::TwoWayLine.engine();
    let mut view = engine.view();
    play(&mut engine, steps);
    let mut second = || {
        let changes = engine.drain_changes();
        apply_view_changes(&mut view, changes.clone());
        assert_eq!(view, engine.view());
        engine.advance(1.0);
        changes
    };
    (0..seconds).map(|_| second()).collect()
}

/// why: the train behind this lock stops at the red signal, and none enters it from the far end, so it lasts its whole time.
#[test]
fn sends_a_lock_when_it_is_made_and_again_when_it_is_released_and_not_in_between() {
    let changes = sent_each_second(&Session::TwoWayLine.lock_prelude(), 150);
    let locks = changes.iter().enumerate();
    let locks: Vec<(usize, usize)> = locks
        .filter_map(|(i, changes)| Some((i, changes.locked_routes.as_ref()?.len())))
        .collect();
    let [(added, 1), (released, 0)] = locks[..] else {
        panic!("sent {locks:?}");
    };
    assert!(released - added >= 119);
}

#[test]
fn sends_a_route_its_signals_and_its_crossing_as_a_train_runs_through() {
    let steps = [
        Step::Command(SimCommand::Run),
        set_route(1, 5, RouteKind::Preferred),
        Step::Advance(10.0),
        set_route(5, 13, RouteKind::Preferred),
    ];
    let changes = sent_each_second(&steps, 400);
    let mut changed: Vec<String> = changes.iter().flat_map(sections).collect();
    changed.sort();
    changed.dedup();
    let mut expected = MOVING.to_vec();
    expected.extend([
        "actionsDue",
        "arrivals",
        "levelCrossings",
        "pendingRoute",
        "routes",
        "scoring",
        "signals",
        "upcoming",
    ]);
    expected.sort();
    assert_eq!(changed, expected);
}
