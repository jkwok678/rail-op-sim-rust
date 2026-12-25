//! What a lock does until it ends.

use super::route_lock::{close_train, locked, run_until_close, two_signals};
use super::signaller::*;
use crate::engine::EngineOptions;
use crate::fixtures::{
    Session, cell, crossed_diagonals, line, name_cells, one_way_line, service, session,
    session_with, signalled_loop, t, timetable,
};
use crate::graph::{NodeId, Seg};
use crate::route_lock::LOCKED_MESSAGE;
use crate::snapshot::{EngineSnapshot, InvalidSnapshotError, parse_engine_snapshot};
use crate::types::BarrierState::{Down, Lowering, Raising, Up};
use crate::types::RouteKind::{Auto, Preferred, Unrestricted};
use crate::types::{SimCommand, TrainStatus, WaitReason};
use crate::view::apply_view_changes;
use crate::view_types::TrainView;

#[test]
fn refuses_a_new_route_over_its_track_and_says_the_track_is_locked() {
    let (mut s, train) = locked();
    take_away(&mut s, train);
    for (from, to, kind) in [(1, 13, Preferred), (7, 13, Preferred), (3, 5, Unrestricted)] {
        let result = try_route(&mut s, cell(from, 0), cell(to, 0), kind);
        assert_eq!(result, refused(LOCKED_MESSAGE));
    }
    let start = SimCommand::CheckRouteStart {
        at: cell(7, 0),
        kind: Auto,
    };
    assert_eq!(s.handle(start), refused(LOCKED_MESSAGE));
    assert!(s.state().routes.is_empty());
    assert!(s.state().pending.is_none());
}

#[test]
fn refuses_a_route_over_track_that_crosses_a_locked_diagonal() {
    let mut s = session(&crossed_diagonals(false));
    let rising = try_route(&mut s, cell(2, 0), cell(6, 1), Preferred);
    assert_eq!(rising, done());
    run(&mut s);
    s.advance(1.0);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run_until_close(&mut s, train, false);
    assert!(lock(&mut s, cell(2, 0)).ok);
    take_away(&mut s, train);
    let falling = |s: &mut Session| try_route(s, cell(6, 0), cell(0, 1), Preferred);
    assert_eq!(falling(&mut s), refused(LOCKED_MESSAGE));
    s.advance(121.0);
    assert_eq!(falling(&mut s), done());
}

#[test]
fn keeps_points_from_being_thrown_by_hand_or_by_another_route() {
    let (mut s, train) = close_train(&signalled_loop(true), 8, Preferred);
    lock(&mut s, cell(1, 0));
    take_away(&mut s, train);
    let lies = s.state().lies.clone();
    assert_eq!(throw(&mut s, cell(6, 0)), refused(LOCKED_MESSAGE));
    let other = try_route(&mut s, cell(4, 1), cell(8, 0), Preferred);
    assert_eq!(other, refused(LOCKED_MESSAGE));
    assert_eq!(s.state().lies, lies);
    s.advance(121.0);
    assert_eq!(throw(&mut s, cell(6, 0)), done());
}

#[test]
fn is_skipped_when_all_automatic_routes_are_set() {
    let mut s = session(&two_signals());
    assert!(s.handle(SimCommand::SetAllAutoRoutes).ok);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run(&mut s);
    let at = route_starts(&s).iter().position(|at| at.gx == 1).unwrap();
    let route = s.state().routes[at].clone();
    while !s.needs_lock(&route) {
        s.advance(0.1);
    }
    assert!(lock(&mut s, cell(1, 0)).ok);
    take_away(&mut s, train);
    assert_eq!(
        s.handle(SimCommand::SetAllAutoRoutes),
        refused("No automatic routes left to set.")
    );
    s.advance(121.0);
    assert!(s.handle(SimCommand::SetAllAutoRoutes).ok);
}

#[test]
fn does_not_bring_a_train_on_over_it() {
    let actions = vec![
        start_new(t("06:00") + 40.0, cell(8, 0), cell(9, 0)),
        finish_exit(t("06:10"), cell(13, 0)),
    ];
    let services = timetable(vec![service("1A01", actions)]);
    let mut s = session_with(&two_signals(), services);
    set(&mut s, 1, 13, Preferred);
    run(&mut s);
    s.advance(1.0);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run_until_close(&mut s, train, false);
    lock(&mut s, cell(1, 0));
    take_away(&mut s, train);
    s.drain_log();
    s.advance(60.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(
        texts(&mut s),
        ["06:00:40 WARNING: 1A01 is unable to start: its start is on locked track."]
    );
    s.advance(70.0);
    let headcodes = s.state().trains.iter().map(|train| train.headcode.as_str());
    assert_eq!(headcodes.collect::<Vec<_>>(), ["1A01"]);
}

#[test]
fn is_someone_elses_route_when_a_train_is_called_on() {
    let mut map = line("X->-PPPP]");
    name_cells(&mut map, &[4, 5, 6, 7], 0, "Bay");
    let services = two_for_the_bay((cell(6, 0), cell(7, 0)), (cell(0, 0), cell(1, 0)));
    let mut s = session_with(&map, services);
    set(&mut s, 1, 5, Unrestricted);
    run(&mut s);
    let waiting = |s: &Session| -> TrainView {
        let mut trains = s.view().trains.into_iter();
        trains.find(|train| train.headcode == "2B02").unwrap()
    };
    let close = (0..600).any(|_| {
        s.advance(0.1);
        s.state().routes.first().is_some_and(|r| s.needs_lock(r))
    });
    assert!(close);
    assert!(lock(&mut s, cell(1, 0)).ok);
    s.advance(60.0);
    assert_eq!(waiting(&s).wait, Some(WaitReason::Signal));
    assert!(!waiting(&s).calling_on_allowed);
    let call_on = SimCommand::CallOn { at: cell(2, 0) };
    assert!(!s.handle(call_on.clone()).ok);
    s.advance(70.0);
    assert!(waiting(&s).calling_on_allowed);
    assert_eq!(s.handle(call_on), done());
}

#[test]
fn a_train_that_passes_the_red_signal_frees_each_cell_and_moves_no_points() {
    let mut s = session(&signalled_loop(true));
    set(&mut s, 1, 8, Preferred);
    run(&mut s);
    let train_id = s.add_train(cell(0, 0), cell(1, 0));
    run_until_close(&mut s, train_id, true);
    lock(&mut s, cell(1, 0));
    let lies = s.state().lies.clone();
    let shown = |s: &Session| -> Vec<Vec<i32>> {
        let locks = s.view().locked_routes;
        let gxs = locks.iter().map(|l| l.segs.iter().map(|seg| seg.gx));
        gxs.map(Iterator::collect).collect()
    };
    let from = |gx: i32| [(gx..=8).collect::<Vec<_>>()];
    assert_eq!(shown(&s), from(1));
    for _ in 0..100 {
        if s.train(train_id).status == TrainStatus::Spad {
            break;
        }
        s.advance(0.5);
    }
    assert_eq!(shown(&s), from(2));
    s.handle(SimCommand::TakeControl { train_id });
    s.handle(SimCommand::MoveForwards { train_id });
    s.advance(30.0);
    assert_eq!(s.front_cell(train_id), cell(2, 0));
    assert_eq!(s.state().counters.spads, 1.0);
    assert_eq!(shown(&s), from(3));
    assert_eq!(s.state().lies, lies);
    assert_eq!(throw(&mut s, cell(6, 0)), refused(LOCKED_MESSAGE));
}

#[test]
fn an_automatic_route_stays_locked_under_a_train_for_the_whole_time() {
    let (mut s, train_id) = close_train(&two_signals(), 13, Auto);
    lock(&mut s, cell(1, 0));
    let locks = s.state().locked_routes.clone();
    assert_eq!(locks.len(), 1);
    s.advance(20.0);
    assert_eq!(s.train(train_id).wait, Some(WaitReason::Signal));
    s.handle(SimCommand::TakeControl { train_id });
    s.handle(SimCommand::PassRed { train_id });
    s.advance(40.0);
    assert!(s.front_cell(train_id).gx > 1);
    assert_eq!(s.state().locked_routes, locks);
    s.advance(61.0);
    assert!(s.state().locked_routes.is_empty());
}

#[test]
fn a_train_that_enters_from_the_far_end_ends_the_lock() {
    let (mut s, train) = locked();
    take_away(&mut s, train);
    s.add_train(cell(13, 0), cell(12, 0));
    s.advance(20.0);
    assert!(s.state().locked_routes.is_empty());
    assert!(texts(&mut s).iter().any(|text| {
        text.contains("entered a route from the wrong end ")
            && text.ends_with("; the route was cancelled")
    }));
}

#[test]
fn tells_clients_which_cells_are_still_locked() {
    let (mut s, train) = close_train(&two_signals(), 13, Preferred);
    run_until_close(&mut s, train, true);
    lock(&mut s, cell(1, 0));
    s.drain_changes();
    let mut view = s.view();
    s.advance(5.0);
    assert_eq!(s.train(train).status, TrainStatus::Spad);
    let changes = s.drain_changes();
    assert_eq!(changes.locked_routes.as_ref().unwrap()[0].segs[0].gx, 2);
    apply_view_changes(&mut view, changes);
    assert_eq!(view, s.view());
}

#[test]
fn runs_out_with_a_train_standing_on_its_points_which_then_stay_fixed() {
    let (mut s, train) = close_train(&signalled_loop(true), 8, Preferred);
    assert!(lock(&mut s, cell(1, 0)).ok);
    take_away(&mut s, train);
    let train_id = s.add_train(cell(1, 0), cell(2, 0));
    s.handle(SimCommand::TakeControl { train_id });
    s.advance(125.0);
    assert_eq!(s.train(train_id).speed, 0.0);
    assert!(s.state().locked_routes.is_empty());
    assert_eq!(
        throw(&mut s, cell(2, 0)),
        refused("A train is on those points.")
    );
}

/// A route set over a crossing at 4, `seconds` ago.
fn over_crossing(seconds: f64) -> Session {
    let mut s = running(&one_way_line("X>--L--->--X"));
    set(&mut s, 1, 11, Preferred);
    s.advance(seconds);
    s
}

#[test]
fn keeps_barriers_down_until_it_ends_and_then_raises_them() {
    let mut s = over_crossing(35.0);
    assert_eq!(barriers(&s), [Down]);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run_until_close(&mut s, train, false);
    assert!(lock(&mut s, cell(1, 0)).ok);
    take_away(&mut s, train);
    for (seconds, state) in [(100.0, Down), (25.0, Raising), (11.0, Up)] {
        s.advance(seconds);
        assert_eq!(barriers(&s), [state]);
    }
}

#[test]
fn cannot_begin_while_barriers_on_the_route_move() {
    let mut s = over_crossing(1.0);
    s.add_train(cell(0, 0), cell(1, 0));
    s.advance(0.5);
    assert_eq!(barriers(&s), [Lowering]);
    assert_eq!(
        lock(&mut s, cell(1, 0)),
        refused("The level crossing on that route is still moving.")
    );
    assert!(s.state().locked_routes.is_empty());
}

#[test]
fn does_not_raise_barriers_under_a_train_standing_on_them_when_it_ends() {
    let mut s = over_crossing(35.0);
    let train_id = s.add_train(cell(0, 0), cell(1, 0));
    run_until_close(&mut s, train_id, false);
    assert!(lock(&mut s, cell(1, 0)).ok);
    s.advance(10.0);
    s.handle(SimCommand::TakeControl { train_id });
    s.handle(SimCommand::Stop { train_id });
    let train = s.train_mut(train_id);
    train.segs = vec![Seg {
        node: NodeId(4),
        entry: 3,
        exit: 5,
    }];
    train.speed = 0.0;
    train.status = TrainStatus::Running;
    train.front_m = 1.0;
    s.advance(130.0);
    assert!(s.state().locked_routes.is_empty());
    assert_eq!(barriers(&s), [Down]);
}

fn save(s: &Session) -> EngineSnapshot {
    parse_engine_snapshot(serde_json::to_value(s.snapshot()).unwrap()).unwrap()
}

#[test]
fn resumes_from_a_save_with_the_right_time_left() {
    let (mut s, train) = locked();
    take_away(&mut s, train);
    s.advance(70.0);
    let mut resumed = Session::new(EngineOptions {
        snapshot: Some(save(&s)),
        ..EngineOptions::new(&two_signals(), timetable(Vec::new()))
    });
    run(&mut resumed);
    assert_eq!(resumed.state().locked_routes, s.state().locked_routes);
    resumed.advance(49.0);
    s.advance(49.0);
    assert_eq!(resumed.state().locked_routes.len(), 1);
    let again = try_route(&mut resumed, cell(1, 0), cell(13, 0), Preferred);
    assert_eq!(again, refused(LOCKED_MESSAGE));
    resumed.advance(2.0);
    s.advance(2.0);
    assert!(resumed.state().locked_routes.is_empty());
    assert!(s.state().locked_routes.is_empty());
}

#[test]
fn a_save_is_refused_when_a_locked_route_names_a_node_the_railway_does_not_have() {
    let mut snapshot = save(&locked().0);
    snapshot.state.locked_routes[0].route.segs[0].node = NodeId(9999);
    let resumed = crate::engine::Engine::new(EngineOptions {
        snapshot: Some(snapshot),
        ..EngineOptions::new(&two_signals(), timetable(Vec::new()))
    });
    assert_eq!(resumed.err(), Some(InvalidSnapshotError::DifferentRailway));
}
