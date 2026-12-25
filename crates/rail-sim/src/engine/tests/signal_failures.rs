use std::collections::BTreeSet;

use rail_core::map::RailMap;
use rail_core::timetable::{Cell, Service};

use crate::chances::{Chances, RAILOS_CHANCES};
use crate::clock::SIM_DT;
use crate::disruptions::DisruptionLevel;
use crate::engine::EngineOptions;
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{
    Session, cell, line, name_cells, one_way_line, service, signalled_loop, t, timetable,
};
use crate::types::{
    CommandResult, LogLevel, RouteKind, SimCommand, TrainId, TrainStatus, WaitReason,
};
use crate::view::apply_view_changes;
use crate::view_types::{ActionDueView, ActionPlace, Due};

const AT_2: &str =
    "Signal at (2, 0) failed when changing aspect. Trains can only pass under signaller control.";

fn with_chances(map: &RailMap, signal: f64, points: f64, seed: u32) -> Session {
    let chances = Chances {
        signal: always(signal),
        points: always(points),
        ..RAILOS_CHANCES
    };
    failing_session(map, timetable(Vec::new()), chances, seed)
}

fn failing(map: &RailMap) -> Session {
    with_chances(map, 1.0, NEVER, 0)
}

fn sound(map: &RailMap) -> Session {
    with_chances(map, NEVER, NEVER, 0)
}

/// Signals for rightward running at 2, 4, 6 and 8, exit at 10.
fn four_signals() -> RailMap {
    one_way_line("X->->->->-X")
}

fn aspects(s: &Session) -> Vec<i32> {
    s.view()
        .signals
        .iter()
        .map(|signal| signal.aspect)
        .collect()
}

fn failed_gxs(s: &Session) -> Vec<i32> {
    failed_cells(s).iter().map(|at| at.gx).collect()
}

fn failures_off(s: &mut Session) {
    let mode = DisruptionLevel::None;
    assert!(s.handle(SimCommand::SetFailureMode { mode }).ok);
}

#[test]
fn stop_the_route_being_set_and_say_so() {
    let mut s = failing(&four_signals());
    assert_eq!(s.handle(route_to(2, 4)), announced(AT_2));
    assert_eq!(s.state().routes, []);
    assert_eq!(s.state().pending, None);
    let line = last_line(&mut s);
    assert_eq!(line.level, LogLevel::Warning);
    assert_eq!(line.text, "06:00:00 WARNING: Signal failed at (2, 0)");
    let screen = "06:00:00: Signal failed at (2, 0)";
    assert_eq!(line.screen.as_deref(), Some(screen));
    assert_eq!(message_texts(&s), [AT_2]);
}

#[test]
fn roll_along_a_route_the_furthest_first() {
    use RouteKind::{Preferred, Unrestricted};
    let nothing: &[i32] = &[];
    for (from, to, kind, expected) in [
        // A route to a signal rolls for all along it.
        (2, 8, Preferred, &[6][..]),
        // One to an exit, or to plain track, leaves out the last.
        (2, 10, Preferred, &[6]),
        (1, 7, Unrestricted, &[4]),
        // The last alone does not roll.
        (8, 10, Preferred, nothing),
    ] {
        let mut s = failing(&four_signals());
        let result = s.handle(SimCommand::SetRoute {
            from: cell(from, 0),
            to: cell(to, 0),
            kind,
            via: Vec::new(),
        });
        assert_eq!(result.ok, expected.is_empty(), "{from} to {to}");
        assert_eq!(failed_gxs(&s), expected, "{from} to {to}");
    }
}

#[test]
fn roll_one_by_one_towards_the_start_until_one_fails() {
    let seen: BTreeSet<Vec<i32>> = (0..80)
        .map(|seed| {
            let mut s = with_chances(&four_signals(), 2.0, NEVER, seed);
            s.handle(route_to(2, 8));
            failed_gxs(&s)
        })
        .collect();
    assert_eq!(seen, BTreeSet::from([vec![], vec![2], vec![4], vec![6]]));
}

#[test]
fn roll_before_the_points_which_then_do_not() {
    let failed = |signal: f64| {
        let mut s = with_chances(&signalled_loop(true), signal, 1.0, 0);
        s.handle(SimCommand::SetRoute {
            from: cell(1, 0),
            to: cell(4, 1),
            kind: RouteKind::Preferred,
            via: Vec::new(),
        });
        failed_cells(&s)
    };
    assert_eq!(failed(1.0), [cell(1, 0)]);
    assert_eq!(failed(NEVER), [cell(2, 0)]);
}

#[test]
fn can_be_ground_signals() {
    let mut s = failing(&line("X-s->-X"));
    s.handle(route_to(2, 4));
    assert_eq!(failed_cells(&s), [cell(2, 0)]);
}

#[test]
fn do_not_roll_for_a_refused_route_all_automatic_routes_or_while_off() {
    let mut s = failing(&four_signals());
    let before = s.state().random;
    assert!(!s.handle(route_to(4, 2)).ok);
    assert!(s.handle(SimCommand::SetAllAutoRoutes).ok);
    s.handle(SimCommand::CancelRoute {
        at: cell(2, 0),
        lock: false,
    });
    failures_off(&mut s);
    assert_eq!(s.handle(route_to(2, 4)), CommandResult::done());
    assert_eq!(s.state().random, before);
}

#[test]
fn a_failed_signal_stays_red_and_shows_as_any_red_to_the_one_behind() {
    let mut s = failing(&four_signals());
    for gx in [6, 2, 4] {
        break_at(&mut s, cell(gx, 0), 60.0);
    }
    assert_eq!(s.handle(route_to(2, 8)), CommandResult::done());
    assert_eq!(s.handle(route_to(8, 10)), CommandResult::done());
    assert_eq!(aspects(&s), [0, 0, 0, 3]);
    let state = s.state_mut();
    for failure in &mut state.failures[1..] {
        failure.repair_at = state.time;
    }
    s.handle(SimCommand::Run);
    for _ in 0..2 {
        s.advance(SIM_DT);
        close_all(&mut s);
    }
    assert_eq!(aspects(&s), [2, 1, 0, 3]);
}

#[test]
fn a_failure_reaches_the_page_though_the_signal_was_red_and_again_once_repaired() {
    let mut s = sound(&four_signals());
    let mut view = s.view();
    let mut drained = |s: &mut Session| {
        apply_view_changes(&mut view, s.drain_changes());
        assert_eq!(view, s.view());
        let signals = view.signals.iter();
        signals.map(|signal| signal.failed).collect::<Vec<_>>()
    };
    break_at(&mut s, cell(4, 0), 1.0);
    assert_eq!(drained(&mut s), [false, true, false, false]);
    s.handle(SimCommand::Run);
    s.advance(120.0);
    assert_eq!(drained(&mut s), [false; 4]);
    let told = "Signal at (4, 0) restored to full working order.";
    assert_eq!(message_texts(&s), [told]);
    let line = last_line(&mut s);
    assert_eq!(line.level, LogLevel::Info);
    let text = "06:01:00: Signal at (4, 0) restored to full working order";
    assert_eq!(line.text, text);
}

#[test]
fn a_failed_signal_is_kept_in_a_saved_session() {
    let mut s = failing(&four_signals());
    s.handle(route_to(2, 4));
    let opened = Session::new(EngineOptions {
        snapshot: Some(saved(&s)),
        ..EngineOptions::new(&four_signals(), timetable(Vec::new()))
    });
    let signals = opened.view().signals;
    let failed: Vec<bool> = signals.iter().map(|signal| signal.failed).collect();
    assert_eq!(failed, [true, false, false, false]);
}

/// A train on its way along automatic routes.
fn through(s: &mut Session) -> TrainId {
    assert!(s.handle(SimCommand::SetAllAutoRoutes).ok);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    s.handle(SimCommand::Run);
    train
}

#[test]
fn a_train_may_fail_a_signal_in_passing_and_it_stays_red_until_its_repair() {
    let mut s = failing(&four_signals());
    through(&mut s);
    s.advance(600.0);
    assert_eq!(failed_cells(&s), [cell(2, 0)]);
    assert_eq!(message_texts(&s), [AT_2]);
    close_all(&mut s);
    failures_off(&mut s);
    s.advance(400.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(aspects(&s), [0, 3, 3, 3]);
    let state = s.state_mut();
    state.failures[0].repair_at = state.time;
    s.advance(1.0);
    assert_eq!(aspects(&s), [3, 3, 3, 3]);
}

#[test]
fn a_train_brakes_for_a_failed_signal_and_shows_as_due_now() {
    let mut s = sound(&four_signals());
    break_at(&mut s, cell(6, 0), 60.0);
    let train_id = through(&mut s);
    s.advance(300.0);
    let train = s.train(train_id);
    assert_eq!(train.status, TrainStatus::Waiting);
    assert_eq!(train.wait, Some(WaitReason::Signal));
    assert_eq!(train.speed, 0.0);
    assert_eq!(s.front_cell(train_id), cell(5, 0));
    assert_eq!(s.state().counters.spads, 0.0);
    let due = ActionDueView {
        headcode: "1A01".to_owned(),
        due: Due::Now,
        place: ActionPlace::Train { train_id },
        delayed: false,
    };
    assert_eq!(s.view().actions_due, [due]);
}

#[test]
fn a_train_may_be_sent_past_a_failed_signal_at_its_usual_speed() {
    let mut s = sound(&four_signals());
    break_at(&mut s, cell(4, 0), 60.0);
    let train_id = through(&mut s);
    s.advance(200.0);
    assert!(s.handle(SimCommand::TakeControl { train_id }).ok);
    assert!(s.handle(SimCommand::PassRed { train_id }).ok);
    let signal = node_on(&s, cell(4, 0));
    let mut on_signal = 0.0;
    while s.state().time < t("06:20") {
        s.advance(SIM_DT);
        let Some(train) = s.state().trains.find(train_id) else {
            break;
        };
        if train.segs.iter().any(|seg| seg.node == signal) {
            on_signal = f64::max(on_signal, train.speed * 3.6);
        }
    }
    assert!(on_signal > 20.0, "{on_signal}");
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().counters.spads, 0.0);
}

#[test]
fn a_train_under_signaller_control_does_not_fail_the_signals_it_passes() {
    let mut s = failing(&four_signals());
    let train_id = through(&mut s);
    s.handle(SimCommand::TakeControl { train_id });
    s.handle(SimCommand::MoveForwards { train_id });
    s.advance(600.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().failures, []);
}

fn bay_service(reference: &str, rear: i32) -> Service {
    let actions = vec![
        start("06:00", rear, rear + 1),
        arrive("Bay", "06:01"),
        remain_here(),
    ];
    service(reference, actions)
}

#[test]
fn a_train_does_not_fail_a_signal_it_is_called_on_past() {
    let at: Cell = cell(3, 0);
    for broken in [false, true] {
        let mut map = line("--->-PPPP]");
        name_cells(&mut map, &[5, 6, 7, 8], 0, "Bay");
        let services = vec![bay_service("1A01", 7), bay_service("2B02", 0)];
        let chances = Chances {
            signal: always(1.0),
            points: always(NEVER),
            ..RAILOS_CHANCES
        };
        let mut s = failing_session(&map, timetable(services), chances, 0);
        if broken {
            break_at(&mut s, at, 60.0);
        }
        s.handle(SimCommand::Run);
        s.advance(60.0);
        assert_eq!(s.handle(SimCommand::CallOn { at }), CommandResult::done());
        s.advance(180.0);
        let expected = if broken { vec![at] } else { Vec::new() };
        assert_eq!(failed_cells(&s), expected);
        assert_eq!(s.state().counters.spads, 0.0);
        let mut trains = s.state().trains.iter();
        let called = trains.find(|train| train.headcode == "2B02").unwrap();
        assert!(s.front_cell(called.id).gx > 4);
    }
}
