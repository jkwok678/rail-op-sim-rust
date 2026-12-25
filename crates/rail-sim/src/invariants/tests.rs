use super::*;
use crate::fixtures::{Session, cell, crossed_diagonals, line, session, signalled_loop};
use crate::graph::RailIndex;
use crate::types::{
    BarrierState, Departure, LockedRoute, PendingRoute, RouteKind, RunStatus, ServiceRun, TrainId,
    TrainStatus,
};
use rail_core::map::RailMap;

const STEP: InvariantOptions = InvariantOptions {
    safe: false,
    toggled_node: None,
    toggled_crossing: None,
    after_command: false,
};

/// What `change` breaks that held before it.
fn broken_by(
    mut s: Session,
    options: InvariantOptions,
    change: impl FnOnce(&mut SimState),
) -> Vec<String> {
    let before = s.state().clone();
    let already = check_invariants(&s, Some(&before), options);
    change(s.state_mut());
    let mut broken = check_invariants(&s, Some(&before), options);
    broken.retain(|message| !already.contains(message));
    broken
}

#[track_caller]
fn breaks(s: Session, change: impl FnOnce(&mut SimState), expected: &str) {
    breaks_with(s, STEP, change, expected);
}

#[track_caller]
fn breaks_with(
    s: Session,
    options: InvariantOptions,
    change: impl FnOnce(&mut SimState),
    expected: &str,
) {
    let broken = broken_by(s, options, change);
    assert!(
        broken.iter().any(|message| message == expected),
        "{expected:?} is not in {broken:#?}"
    );
}

fn with_route(map: &RailMap, from: i32, to: i32, kind: RouteKind) -> Session {
    let mut s = session(map);
    let result = s.handle(SimCommand::SetRoute {
        from: cell(from, 0),
        to: cell(to, 0),
        kind,
        via: Vec::new(),
    });
    assert!(result.ok, "{result:?}");
    s
}

/// `X`(0) `>`(1) `-`(2) `>`(3) `-`(4) `X`(5), with a preferred route `R1` over cells 1 and 2. A node's id is its cell.
fn routed() -> Session {
    with_route(&line("X>->-X"), 1, 3, RouteKind::Preferred)
}

/// An automatic route `R1` out of the railway, over cells 3 to 5.
fn routed_out() -> Session {
    with_route(&line("X>->-X"), 3, 5, RouteKind::Auto)
}

/// Points at (2, 0), with the route `R1` over them from the signal before.
fn routed_over_points() -> Session {
    with_route(&signalled_loop(true), 1, 3, RouteKind::Preferred)
}

fn points(s: &Session) -> NodeId {
    node_at(s.graph(), cell(2, 0)).unwrap()
}

fn node(id: u32) -> NodeId {
    NodeId(id)
}

fn throw(state: &mut SimState, points: NodeId) {
    state.lies[points] = RailIndex(0);
}

fn failure(id: NodeId) -> Failure {
    Failure {
        node: id,
        failed_at: 0.0,
        repair_at: 99_999.0,
    }
}

#[test]
fn only_wrecks_share_a_rail() {
    let two_trains = || {
        let mut s = session(&line("X------X"));
        s.add_train(cell(1, 0), cell(2, 0));
        s.add_train(cell(4, 0), cell(5, 0));
        s
    };
    let run_together = |state: &mut SimState| {
        let segs = state.trains[TrainId(1)].segs.clone();
        state.trains[TrainId(2)].segs = segs;
    };
    breaks(
        two_trains(),
        run_together,
        "I1: trains 1, 2 share occupancy key 2",
    );
    let wreck = |state: &mut SimState| {
        run_together(state);
        for train in state.trains.iter_mut() {
            train.status = TrainStatus::Crashed;
        }
    };
    assert_eq!(broken_by(two_trains(), STEP, wreck), [""; 0]);
}

#[test]
fn points_move_only_when_free_and_for_a_reason() {
    let map = signalled_loop(true);
    let s = session(&map);
    let at = points(&s);
    breaks(
        s,
        |state| throw(state, at),
        "I2: switch 2,0 (1→0) moved with no route committing and no toggle",
    );
    let toggled = InvariantOptions {
        toggled_node: Some(at),
        ..STEP
    };
    let clicked = broken_by(session(&map), toggled, |state| throw(state, at));
    assert_eq!(clicked, [""; 0]);

    let mut under_a_train = session(&map);
    under_a_train.add_train(cell(1, 0), cell(2, 0));
    breaks(
        under_a_train,
        |state| throw(state, at),
        "I2: switch 2,0 (1→0) moved while a train was on it",
    );
    breaks(
        routed_over_points(),
        |state| throw(state, at),
        "I2: switch 2,0 (1→0) moved while locked by a set route",
    );
}

#[test]
fn points_lie_the_way_a_route_needs() {
    let s = routed_over_points();
    let at = points(&s);
    breaks(
        s,
        |state| throw(state, at),
        "I2: route R1 needs points 2,0 the other way",
    );
}

#[test]
fn a_toggle_does_not_excuse_points_a_route_is_being_set_over() {
    let mut s = routed_over_points();
    let at = points(&s);
    let state = s.state_mut();
    let route = state.routes.remove(0);
    state.pending = Some(PendingRoute {
        route,
        commit_at: 99_999.0,
        lies: Vec::new(),
    });
    let toggled = InvariantOptions {
        toggled_node: Some(at),
        ..STEP
    };
    breaks_with(
        s,
        toggled,
        |state| throw(state, at),
        "I2: switch 2,0 (1→0) moved with no route committing and no toggle",
    );
}

#[test]
fn two_routes_never_hold_one_rail() {
    let copy = |state: &mut SimState| {
        let mut other = state.routes[0].clone();
        other.id = "R9".to_owned();
        state.routes.push(other);
    };
    breaks(routed(), copy, "I3: routes R1 and R9 both hold key 2");
}

#[test]
fn a_train_is_in_one_piece() {
    let train = || {
        let mut s = session(&line("X------X"));
        s.add_train(cell(1, 0), cell(2, 0));
        s
    };
    let segs = |state: &mut SimState| std::mem::take(&mut state.trains[TrainId(1)].segs);
    breaks(
        train(),
        |state| drop(segs(state)),
        "I4: train 1 covers no segments",
    );
    let turn = |state: &mut SimState| {
        let mut turned = segs(state);
        turned.reverse();
        state.trains[TrainId(1)].segs = turned;
    };
    breaks(train(), turn, "I4: train 1 segments 0→1 do not join");
}

#[test]
fn a_train_never_runs_on_through_points_set_against_it() {
    let mut s = session(&signalled_loop(true));
    let at = points(&s);
    s.add_train(cell(2, 0), cell(3, 0));
    breaks(
        s,
        |state| throw(state, at),
        "I12: train 1 ran through points set against it",
    );
}

#[test]
fn a_route_gives_way_under_a_train() {
    let stand_on_it = |state: &mut SimState| {
        let segs = state.routes[0].segs.clone();
        state.trains[TrainId(1)].segs = segs;
    };
    let mut s = routed();
    s.add_train(cell(4, 0), cell(5, 0));
    breaks(
        s,
        stand_on_it,
        "I4: route R1 still holds track under a train",
    );
}

#[test]
fn a_route_is_in_one_piece() {
    let turn = |state: &mut SimState| state.routes[0].segs.reverse();
    breaks(routed(), turn, "I4: route R1 segments 0→1 do not join");
}

#[test]
fn a_route_ends_and_starts_where_it_may() {
    let clear = |state: &mut SimState| state.routes[0].segs.clear();
    breaks(routed(), clear, "I6: route R1 holds no segments");
    let shorten = |state: &mut SimState| state.routes[0].segs.truncate(1);
    let expected = "I6: preferred route R1 does not end at a signal";
    breaks(routed(), shorten, expected);
    let cut_the_start = |state: &mut SimState| {
        state.routes[0].segs.remove(0);
    };
    let expected = "I6: automatic route R1 does not start at a signal";
    breaks(routed_out(), cut_the_start, expected);
}

#[test]
fn signs_of_authority_name_a_train_that_is_there() {
    let call_on = |state: &mut SimState| state.calling_on_signals.push(node(1));
    let expected = "I4: signal node 1 shows calling-on for no train";
    breaks(routed(), call_on, expected);
    let run = |state: &mut SimState| {
        state.runs.push(ServiceRun {
            service: "1A01".to_owned(),
            repeat: 2,
            status: RunStatus::Running,
            blocked_reported: false,
            train_id: Some(TrainId(7)),
        });
    };
    breaks(routed(), run, "I4: run 1A01#2 points at gone train 7");
}

#[test]
fn a_departure_is_kept_once_for_an_automatic_route_out() {
    let left = |state: &mut SimState, exit, clears_at| {
        let exit = node(exit);
        state.departures.push(Departure { exit, clears_at });
    };
    let in_order = [1.0, 2.0, 3.0];
    assert_eq!(
        broken_by(routed_out(), STEP, |state| left(state, 5, in_order)),
        [""; 0]
    );
    let twice = |state: &mut SimState| {
        left(state, 5, in_order);
        left(state, 5, in_order);
    };
    let expected = "I4: two departures are kept for one exit: 5, 5";
    breaks(routed_out(), twice, expected);
    let elsewhere = |state: &mut SimState| left(state, 0, in_order);
    let expected = "I4: a departure is kept at 0 with no route";
    breaks(routed_out(), elsewhere, expected);
    let inside = |state: &mut SimState| left(state, 4, in_order);
    let expected = "I4: a train left at node 4, which is not an exit";
    breaks(routed_out(), inside, expected);
    let out_of_order = |state: &mut SimState| left(state, 5, [1.0, 3.0, 2.0]);
    let expected = "I4: signals before exit 5 clear out of order";
    breaks(routed_out(), out_of_order, expected);
}

#[test]
fn a_signal_shows_what_the_way_ahead_allows() {
    let clear = |state: &mut SimState| state.aspects[node(3)] = 2;
    breaks(routed(), clear, "I4: signal 3 shows 2, recomputed 0");
    breaks(
        routed(),
        clear,
        "I4: signal 3 shows 2 with no clear route ahead of it",
    );
    let danger = |state: &mut SimState| state.aspects[node(1)] = 0;
    breaks(routed(), danger, "I4: signal 1 shows 0, recomputed 1");
}

#[test]
fn trains_and_routes_never_cross_at_a_corner() {
    let crossed = || {
        let mut s = session(&crossed_diagonals(false));
        s.add_train(cell(3, 0), cell(4, 1));
        s.add_train(cell(4, 0), cell(3, 1));
        s
    };
    let options = InvariantOptions::default();
    let expected = "I5: train 1 and train 2 cross at the corner 3.5,0.5".to_owned();
    assert!(check_invariants(&crossed(), None, options).contains(&expected));

    let mut wrecked = crossed();
    for id in [1, 2] {
        wrecked.train_mut(TrainId(id)).status = TrainStatus::Crashed;
    }
    assert_eq!(check_invariants(&wrecked, None, options), [""; 0]);
}

/// why: a train may reach a corner while a route over it is still setting, but not once it has set.
#[test]
fn a_train_crosses_only_a_route_that_is_still_setting() {
    let set = || {
        let mut s = session(&crossed_diagonals(false));
        let result = s.handle(SimCommand::SetRoute {
            from: cell(2, 0),
            to: cell(6, 1),
            kind: RouteKind::Preferred,
            via: Vec::new(),
        });
        assert!(result.ok, "{result:?}");
        s.add_train(cell(4, 0), cell(3, 1));
        s
    };
    let messages = |s: &Session| check_invariants(s, None, InvariantOptions::default());
    let expected = "I5: route R1 and train 1 cross at the corner 3.5,0.5".to_owned();
    assert!(messages(&set()).contains(&expected));

    let mut setting = set();
    let state = setting.state_mut();
    let route = state.routes.remove(0);
    state.aspects.0.fill(0);
    state.pending = Some(PendingRoute {
        route,
        commit_at: 99_999.0,
        lies: Vec::new(),
    });
    assert_eq!(messages(&setting), [""; 0]);
}

fn route_lock(state: &mut SimState, id: &str) {
    let mut route = state.routes.remove(0);
    route.id = id.to_owned();
    state.aspects[node(1)] = 0;
    state.locked_routes.push(LockedRoute {
        route,
        release_at: state.time + 60.0,
        part_of: None,
    });
}

#[test]
fn a_locked_route_keeps_its_track_to_itself() {
    let locked = || {
        let mut s = routed();
        route_lock(s.state_mut(), "R2");
        s
    };
    let set_again = |id: &'static str| {
        move |state: &mut SimState| {
            let mut route = state.locked_routes[0].route.clone();
            route.id = id.to_owned();
            state.routes.push(route);
        }
    };
    assert_eq!(broken_by(locked(), STEP, |_| {}), [""; 0]);
    let expected = "I8: locked route R2 is also a set route";
    breaks(locked(), set_again("R2"), expected);
    let expected = "I8: route R3 runs over locked route R2";
    breaks(locked(), set_again("R3"), expected);
    let clear = |state: &mut SimState| state.aspects[node(1)] = 1;
    let expected = "I8: signal 1 on locked route R2 is not red";
    breaks(locked(), clear, expected);
    for (due, text) in [(0.0, "21600"), (121.0, "21721")] {
        let hold = |state: &mut SimState| state.locked_routes[0].release_at = state.time + due;
        let expected = format!("I8: locked route R2 is due at {text}, now 21600");
        breaks(locked(), hold, &expected);
    }
}

#[test]
fn points_stay_where_they_are_under_a_locked_route() {
    let mut s = routed_over_points();
    let at = points(&s);
    let state = s.state_mut();
    let route = state.routes.remove(0);
    state.locked_routes.push(LockedRoute {
        route,
        release_at: state.time + 60.0,
        part_of: None,
    });
    let expected = format!("I8: points {} moved under locked route R1", at.0);
    breaks(s, |state| throw(state, at), &expected);
}

/// A crossing at cell 3, its barriers down.
fn lowered(by_hand: bool) -> Session {
    let mut s = session(&line("X>-L->-X"));
    let crossing = &mut s.state_mut().crossings[0];
    crossing.barriers = BarrierState::Down;
    crossing.manual = by_hand;
    s
}

fn barriers(to: BarrierState, by_hand: bool) -> impl Fn(&mut SimState) + Copy {
    move |state| {
        state.crossings[0].barriers = to;
        state.crossings[0].manual = by_hand;
    }
}

#[test]
fn barriers_lowered_by_hand_rise_only_by_hand() {
    use BarrierState::{Lowering, Raising, Up};
    let expected = "I7: crossing 0 at 3 is up but still marked as lowered by hand";
    breaks(lowered(true), barriers(Up, true), expected);
    let expected = "I7: crossing 0 at 3 lost its hand-lowered mark before it was up";
    breaks(lowered(true), barriers(Lowering, false), expected);
    let expected = "I7: crossing 0 at 3 was lowered by hand and rose by itself";
    breaks(lowered(true), barriers(Raising, true), expected);
    let clicked = InvariantOptions {
        toggled_crossing: Some(0),
        ..STEP
    };
    let raised = broken_by(lowered(true), clicked, barriers(Raising, true));
    assert_eq!(raised, [""; 0]);
}

#[test]
fn barriers_never_start_to_rise_under_a_train_or_a_route() {
    let raise = barriers(BarrierState::Raising, false);
    assert_eq!(broken_by(lowered(false), STEP, raise), [""; 0]);
    let mut s = lowered(false);
    s.add_train(cell(2, 0), cell(3, 0));
    breaks(s, raise, "I7: crossing 0 at 3 began to rise under a train");

    let routed = || {
        let mut s = with_route(&line("X>-L->-X"), 1, 5, RouteKind::Preferred);
        s.state_mut().crossings[0].barriers = BarrierState::Down;
        s
    };
    let expected = "I7: crossing 0 at 3 began to rise under a route";
    breaks(routed(), raise, expected);
    // why: a step looks at the routes it began with, and a command at the ones it left.
    let cancel = |state: &mut SimState| {
        state.routes.clear();
        state.aspects[node(1)] = 0;
        raise(state);
    };
    breaks(routed(), cancel, expected);
    let command = InvariantOptions {
        after_command: true,
        ..STEP
    };
    assert_eq!(broken_by(routed(), command, cancel), [""; 0]);
    let mut locked = routed();
    route_lock(locked.state_mut(), "R2");
    breaks(locked, raise, expected);
}

#[test]
fn failed_points_stay_where_they_are() {
    let mut s = session(&signalled_loop(true));
    let at = points(&s);
    s.state_mut().failures.push(failure(at));
    let expected = format!("I13: failed points {} moved", at.0);
    breaks(s, |state| throw(state, at), &expected);

    let expected = format!("I13: route R1 needs failed points {} the other way", at.0);
    let fail_the_wrong_way = |state: &mut SimState| {
        throw(state, at);
        state.failures.push(failure(at));
    };
    breaks(routed_over_points(), fail_the_wrong_way, &expected);
}

#[test]
fn a_failed_signal_is_red_and_was_red_or_under_a_train() {
    let fail = |state: &mut SimState| state.failures.push(failure(node(1)));
    breaks(routed(), fail, "I14: failed signal 1 is not red");
    let expected = "I14: signal 1 failed while clear ahead";
    breaks(routed(), fail, expected);

    let mut entered = routed();
    entered.add_train(cell(4, 0), cell(5, 0));
    let enter = |state: &mut SimState| {
        fail(state);
        let segs = state.routes[0].segs.clone();
        state.trains[TrainId(1)].segs = segs;
    };
    let broken = broken_by(entered, STEP, enter);
    assert!(!broken.iter().any(|m| m == expected), "{broken:#?}");
}

#[test]
fn safe_play_has_no_accident() {
    let safe = InvariantOptions { safe: true, ..STEP };
    let accident = |state: &mut SimState| {
        state.counters.spads = 1.0;
        state.counters.crashed_trains = 2.0;
        state.counters.derailments = 3.0;
    };
    let expected = "safe: 1 SPADs, 2 crashed trains and 3 derailments";
    breaks_with(routed(), safe, accident, expected);
    assert_eq!(broken_by(routed(), STEP, accident), [""; 0]);
}

/// why: the checks run on every step of every property, so a session that says nothing must really have been looked at.
#[test]
#[should_panic(expected = "I4: signal 1 shows 3, recomputed 0")]
fn a_test_session_fails_on_a_broken_rule() {
    let mut s = session(&line("X>->-X"));
    s.state_mut().aspects[node(1)] = 3;
    s.advance(0.0);
}
