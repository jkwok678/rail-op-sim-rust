use std::collections::BTreeSet;

use rail_core::map::RailMap;
use rail_core::timetable::Cell;

use crate::chances::{Chances, RAILOS_CHANCES};
use crate::clock::SIM_DT;
use crate::disruptions::DisruptionLevel;
use crate::engine::{Engine, EngineOptions};
use crate::fixtures::play::*;
use crate::fixtures::{
    Session, cell, crossover_points, passing_loop, signalled_loop, t, timetable,
};
use crate::graph::{NodeId, RailIndex};
use crate::snapshot::InvalidSnapshotError;
use crate::types::{CommandResult, LogLevel, RouteKind, SimCommand};

fn failing_with(map: &RailMap, one_in: f64, seed: u32) -> Session {
    let chances = Chances {
        points: always(one_in),
        signal: always(NEVER),
        ..RAILOS_CHANCES
    };
    failing_session(map, timetable(Vec::new()), chances, seed)
}

fn failing(map: &RailMap) -> Session {
    failing_with(map, 1.0, 0)
}

fn sound(map: &RailMap) -> Session {
    failing_with(map, NEVER, 0)
}

fn lie(s: &Session, at: Cell) -> RailIndex {
    s.state().lies[node_on(s, at)]
}

fn toggle(s: &mut Session, at: Cell) -> CommandResult {
    s.handle(SimCommand::TogglePoints { at })
}

/// Sets the passing loop's route the long way round.
fn loop_route(s: &mut Session) -> CommandResult {
    s.handle(SimCommand::SetRoute {
        from: cell(0, 0),
        to: cell(7, 0),
        kind: RouteKind::Preferred,
        via: vec![cell(3, 1)],
    })
}

fn pairs(cells: &[Cell]) -> Vec<(i32, i32)> {
    cells.iter().map(|at| (at.gx, at.gy)).collect()
}

#[test]
fn points_that_fail_as_a_route_is_set_stay_and_stop_the_route() {
    let mut s = failing(&passing_loop());
    let before = s.state().lies.clone();
    let message = "Points at (2, 0) failed during route setting.";
    assert_eq!(loop_route(&mut s), announced(message));
    assert_eq!(failed_cells(&s), [cell(2, 0)]);
    assert_eq!(s.state().lies, before);
    assert_eq!(s.state().routes, []);
    assert_eq!(s.state().pending, None);
    let line = last_line(&mut s);
    assert_eq!(line.level, LogLevel::Warning);
    assert_eq!(line.text, "06:00:00 WARNING: Points failed at (2, 0)");
    let screen = "06:00:00: Points failed at (2, 0)";
    assert_eq!(line.screen.as_deref(), Some(screen));
    assert_eq!(message_texts(&s), [message]);
}

#[test]
fn points_roll_in_order_along_the_route_until_one_fails() {
    let seen: BTreeSet<_> = (0..50)
        .map(|seed| {
            let mut s = failing_with(&passing_loop(), 2.0, seed);
            loop_route(&mut s);
            pairs(&failed_cells(&s))
        })
        .collect();
    assert_eq!(seen, BTreeSet::from([vec![], vec![(2, 0)], vec![(5, 0)]]));
}

#[test]
fn points_do_not_roll_when_they_already_lie_the_right_way() {
    let mut s = failing(&passing_loop());
    let before = s.state().random;
    assert_eq!(s.handle(route_to(0, 7)), CommandResult::done());
    assert_eq!(s.state().random, before);
}

#[test]
fn a_route_may_use_failed_points_as_they_lie_or_go_another_way() {
    let mut s = sound(&passing_loop());
    toggle(&mut s, cell(2, 0));
    break_at(&mut s, cell(2, 0), 60.0);
    assert_eq!(s.handle(route_to(0, 7)), CommandResult::done());
    let by_loop = node_on(&s, cell(3, 1));
    let route = &s.state().routes[0];
    assert!(route.segs.iter().any(|seg| seg.node == by_loop));
}

#[test]
fn a_route_is_refused_when_it_needs_failed_points_the_other_way() {
    let mut s = sound(&passing_loop());
    break_at(&mut s, cell(2, 0), 60.0);
    let refusal = CommandResult::refused("Points on that route have failed.");
    assert_eq!(loop_route(&mut s), refusal);
}

#[test]
fn a_refused_route_gives_another_reason_when_that_is_what_stops_it() {
    let mut s = sound(&passing_loop());
    break_at(&mut s, cell(2, 0), 60.0);
    s.add_train(cell(3, 0), cell(4, 0));
    let result = s.handle(route_to(0, 7));
    assert!(!result.ok);
    assert!(result.message.unwrap().contains("have failed"));

    s.state_mut().failures.clear();
    break_at(&mut s, cell(5, 0), 60.0);
    s.add_train(cell(3, 1), cell(4, 1));
    let result = s.handle(route_to(0, 7));
    assert!(!result.ok);
    assert!(!result.message.unwrap().contains("failed"));
}

#[test]
fn points_that_fail_by_hand_refuse_to_change_until_repaired() {
    let mut s = failing(&passing_loop());
    let before = s.state().lies.clone();
    assert_eq!(
        toggle(&mut s, cell(2, 0)),
        announced("Points at (2, 0) failed during an attempt to change manually.")
    );
    close_all(&mut s);
    let refusal = CommandResult::refused("Points failed, unable to change.");
    assert_eq!(toggle(&mut s, cell(2, 0)), refusal);
    assert_eq!(s.state().lies, before);
}

/// The two ends of the crossover.
const ENDS: [Cell; 2] = [Cell { gx: 2, gy: 0 }, Cell { gx: 3, gy: 1 }];

#[test]
fn neither_end_of_a_crossover_moves_if_either_fails_and_both_may() {
    let mut seen = BTreeSet::new();
    for seed in 0..50 {
        let mut s = failing_with(&crossover_points(), 2.0, seed);
        let before = s.state().lies.clone();
        toggle(&mut s, ENDS[0]);
        let failed = failed_cells(&s);
        assert_eq!(s.state().messages.len(), failed.len());
        if failed.is_empty() {
            for at in ENDS {
                assert_ne!(lie(&s, at), before[node_on(&s, at)]);
            }
        } else {
            assert_eq!(s.state().lies, before);
        }
        seen.insert(pairs(&failed));
    }
    let [lower, upper] = [(2, 0), (3, 1)];
    assert_eq!(
        seen,
        BTreeSet::from([vec![], vec![lower], vec![upper], vec![lower, upper]])
    );
}

#[test]
fn only_the_end_clicked_moves_when_the_other_had_already_failed() {
    let mut s = sound(&crossover_points());
    break_at(&mut s, ENDS[1], 60.0);
    let before = ENDS.map(|at| lie(&s, at));
    assert_eq!(toggle(&mut s, ENDS[0]), CommandResult::done());
    let moved = [RailIndex(1 - before[0].0), before[1]];
    assert_eq!(ENDS.map(|at| lie(&s, at)), moved);
}

#[test]
fn a_click_refused_for_another_reason_rolls_for_nothing() {
    let mut s = failing(&passing_loop());
    s.add_train(cell(1, 0), cell(2, 0));
    let before = s.state().random;
    assert!(!toggle(&mut s, cell(2, 0)).ok);
    s.handle(SimCommand::Run);
    s.handle(SimCommand::Pause);
    assert!(!toggle(&mut s, cell(5, 0)).ok);
    assert_eq!(s.state().random, before);
    assert_eq!(s.state().failures, []);
}

#[test]
fn a_repair_is_told_one_at_a_time_and_the_points_work_again() {
    let mut s = sound(&passing_loop());
    break_at(&mut s, cell(2, 0), 1.0);
    break_at(&mut s, cell(5, 0), 1.0);
    s.handle(SimCommand::Run);
    s.advance(300.0);
    let stopped = s.state().time;
    assert!((stopped - t("06:00") - 60.0).abs() < SIM_DT * 1.5);
    let told = "Points at (2, 0) restored to full working order.";
    assert_eq!(message_texts(&s), [told]);
    let line = last_line(&mut s);
    let text = "06:01:00: Points at (2, 0) restored to full working order";
    assert_eq!(line.level, LogLevel::Info);
    assert_eq!(line.text, text);
    assert_eq!(line.screen.as_deref(), Some(text));
    assert!(!toggle(&mut s, cell(2, 0)).ok);
    close_all(&mut s);
    assert_eq!(toggle(&mut s, cell(2, 0)), CommandResult::done());
    s.advance(300.0);
    assert!((s.state().time - stopped - SIM_DT).abs() < 0.005);
    assert_eq!(s.state().failures, []);
}

/// A train's fastest speed on the way and over the points at (6, 0), in km/h.
///
/// why: failed as they lie and set by hand, so the only thing under test is the speed.
fn cross(diverging: bool) -> (f64, f64) {
    let mut s = sound(&signalled_loop(true));
    if diverging {
        toggle(&mut s, cell(2, 0));
        toggle(&mut s, cell(6, 0));
    }
    break_at(&mut s, cell(6, 0), 60.0);
    assert_eq!(s.handle(route_to(1, 8)), CommandResult::done());
    let id = s.add_train(cell(0, 0), cell(1, 0));
    let node = node_on(&s, cell(6, 0));
    s.handle(SimCommand::Run);
    let (mut fastest, mut on_points) = (0.0, 0.0);
    while let Some(train) = s.state().trains.find(id) {
        assert!(s.state().time < t("06:15"));
        let was_on = train.segs.iter().any(|seg| seg.node == node);
        s.advance(SIM_DT);
        let Some(train) = s.state().trains.find(id) else {
            break;
        };
        fastest = f64::max(fastest, train.speed);
        // why: the step that reaches the points is still braking for them.
        if was_on {
            on_points = f64::max(on_points, train.speed);
        }
    }
    (fastest * 3.6, on_points * 3.6)
}

#[test]
fn a_train_keeps_to_10_km_h_over_failed_points_on_either_leg() {
    for diverging in [false, true] {
        let (fastest, on_points) = cross(diverging);
        assert!(on_points <= 10.0 + 1e-6, "{on_points}");
        assert!(on_points > 9.0, "{on_points}");
        assert!(fastest > 20.0, "{fastest}");
    }
}

#[test]
fn draws_nothing_while_off_however_often_points_move() {
    let mut s = failing(&passing_loop());
    let mode = DisruptionLevel::None;
    s.handle(SimCommand::SetFailureMode { mode });
    let before = s.state().random;
    for _ in 0..20 {
        assert_eq!(toggle(&mut s, cell(2, 0)), CommandResult::done());
    }
    assert_eq!(loop_route(&mut s), CommandResult::done());
    assert_eq!(s.state().random, before);
}

#[test]
fn a_saved_session_keeps_its_failures_and_none_on_track_that_cannot_fail() {
    let mut s = failing(&passing_loop());
    toggle(&mut s, cell(2, 0));
    let map = passing_loop();
    let open = |node: NodeId| {
        let mut snapshot = saved(&s);
        snapshot.state.failures[0].node = node;
        Engine::new(EngineOptions {
            snapshot: Some(snapshot),
            ..EngineOptions::new(&map, timetable(Vec::new()))
        })
    };
    let opened = open(s.state().failures[0].node).unwrap();
    assert_eq!(opened.state().failure_mode, DisruptionLevel::Major);
    assert_eq!(opened.state().failures, s.state().failures);
    for node in [node_on(&s, cell(0, 0)), NodeId(999)] {
        let refused = open(node).err();
        assert_eq!(refused, Some(InvalidSnapshotError::DifferentRailway));
    }
}
