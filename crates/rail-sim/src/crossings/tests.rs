use super::*;
use crate::context::testing::{empty_state, train};
use crate::fixtures::*;
use crate::graph::build_graph;
use crate::types::{RouteKind, Train};

/// A crossing at (3, 0), with the clock running.
fn guarded() -> (RailGraph, SimState) {
    let graph = build_graph(&line("X>-L-X"));
    let mut state = empty_state(&graph);
    state.crossings = initial_crossings(&graph);
    state.run = RunState::Running;
    (graph, state)
}

const AT: Cell = Cell { gx: 3, gy: 0 };

fn over() -> Seg {
    Seg {
        node: NodeId(3),
        entry: 3,
        exit: 5,
    }
}

fn route_over() -> Route {
    Route {
        id: "R1".to_owned(),
        kind: RouteKind::Preferred,
        segs: vec![over()],
    }
}

fn work(graph: &RailGraph, state: &mut SimState, seconds: f64) -> PerformanceLog {
    let mut log = PerformanceLog::new();
    state.time += seconds;
    work_crossings(graph, state, &mut log);
    log
}

#[test]
fn barriers_take_30_seconds_to_lower_for_a_route_and_rise_after_it() {
    let (graph, mut state) = guarded();
    state.routes.push(route_over());
    lower_crossings_on(&graph, &mut state, &route_over());
    assert!(crossing_changing(&graph, &state, &[over()]));
    assert!(hits_road_traffic(&graph, &state, over(), 1.0));
    assert!(!hits_road_traffic(&graph, &state, over(), 0.2));

    work(&graph, &mut state, 30.0);
    assert!(crossing_open(&graph, &state, NodeId(3)));
    work(&graph, &mut state, 60.0);
    assert_eq!(state.crossings[0].barriers, BarrierState::Down);

    state.routes.clear();
    work(&graph, &mut state, 0.0);
    assert_eq!(state.crossings[0].barriers, BarrierState::Raising);
    assert_eq!(state.counters.excess_lc_down_mins, 1.0);
    work(&graph, &mut state, 10.0);
    assert_eq!(state.crossings[0].barriers, BarrierState::Up);
}

#[test]
fn barriers_move_at_once_before_the_clock_starts() {
    let (graph, mut state) = guarded();
    state.run = RunState::Prestart;
    lower_crossings_on(&graph, &mut state, &route_over());
    assert_eq!(state.crossings[0].barriers, BarrierState::Down);
}

#[test]
fn barriers_take_the_same_real_time_at_a_slow_clock() {
    let (graph, mut state) = guarded();
    state.speed = 0.5;
    lower_crossings_on(&graph, &mut state, &route_over());
    assert_eq!(state.crossings[0].change_at, state.time + 15.0);
}

#[test]
fn three_minutes_down_are_allowed_once_a_train_has_crossed() {
    let (graph, mut state) = guarded();
    lower_crossings_on(&graph, &mut state, &route_over());
    state.trains.push(Train {
        segs: vec![over()],
        ..train(1)
    });
    work(&graph, &mut state, 30.0);
    state.trains.remove(crate::types::TrainId(1));
    work(&graph, &mut state, 240.0);
    assert_eq!(state.counters.excess_lc_down_mins, 1.0);
}

#[test]
fn a_crossing_lowered_by_hand_warns_once_and_rises_only_by_hand() {
    let (graph, mut state) = guarded();
    assert!(toggle_crossing(&graph, &mut state, AT).ok);
    assert_eq!(
        toggle_crossing(&graph, &mut state, AT),
        CommandResult::refused("That level crossing is still moving.")
    );
    let log = work(&graph, &mut state, 30.0);
    assert_eq!(
        log.lines[0].text,
        "06:00:30 WARNING: The level crossing at 3, 0 was lowered by hand and has no route or train over it. Click it to raise it."
    );
    assert!(work(&graph, &mut state, 30.0).lines.is_empty());

    state.routes.push(route_over());
    assert_eq!(
        toggle_crossing(&graph, &mut state, AT),
        CommandResult::refused("A route is set over that level crossing.")
    );
    state.routes.clear();
    assert!(toggle_crossing(&graph, &mut state, AT).ok);
    assert_eq!(state.crossings[0].barriers, BarrierState::Raising);
}

#[test]
fn refuses_a_click_that_can_do_nothing() {
    let (graph, mut state) = guarded();
    let refused = |state: &mut SimState, at, message: &str| {
        assert_eq!(
            toggle_crossing(&graph, state, at),
            CommandResult::refused(message)
        );
    };
    let beside = cell(2, 0);
    refused(&mut state, beside, "That is not a level crossing.");
    state.run = RunState::Paused;
    refused(
        &mut state,
        AT,
        "Level crossings cannot be changed while paused.",
    );
    state.run = RunState::Running;
    state.crossings[0].barriers = BarrierState::Down;
    refused(
        &mut state,
        AT,
        "That level crossing was lowered for a route. It rises by itself.",
    );
    state.crossings[0].manual = true;
    state.trains.push(Train {
        segs: vec![over()],
        ..train(1)
    });
    refused(&mut state, AT, "A train is on that level crossing.");
}
