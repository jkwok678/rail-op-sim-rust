use rail_core::map::RailMap;

use super::signaller::*;
use crate::fixtures::{Session, cell, line, one_way_line, session};
use crate::graph::seg_length;
use crate::types::RouteKind::{self, Auto, Preferred};
use crate::types::{CommandResult, LogLevel, SimCommand, TrainId};

/// X(0) >(1) five plain cells, >(7) five plain cells, X(13): two signals on one route.
pub(super) fn two_signals() -> RailMap {
    one_way_line("X>----->-----X")
}

/// The refusal that a lock would turn into a cancel.
fn asks_for_a_lock() -> CommandResult {
    CommandResult {
        can_lock: true,
        ..refused("A moving train is on that route or coming towards it.")
    }
}

/// Runs until cancelling the first route needs a lock. With `late` it runs on
/// until the train is nearly in its next cell, too close to stop at a signal
/// that goes red.
pub(super) fn run_until_close(s: &mut Session, train: TrainId, late: bool) {
    const LATE_M: f64 = 8.0;
    run(s);
    for _ in 0..1200 {
        let ahead = s.train(train);
        let left = seg_length(s.graph(), *ahead.segs.last().unwrap()) - ahead.front_m;
        let close = s.state().routes.first().is_some_and(|r| s.needs_lock(r));
        if close && (!late || left < LATE_M) {
            return;
        }
        s.advance(0.1);
    }
    panic!("the train never came close to the route");
}

/// A train enters at the exit and runs towards a route from the first signal at 1.
pub(super) fn close_train(map: &RailMap, to: i32, kind: RouteKind) -> (Session, TrainId) {
    let mut s = session(map);
    set(&mut s, 1, to, kind);
    run(&mut s);
    s.advance(1.0);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run_until_close(&mut s, train, false);
    (s, train)
}

/// As `close_train` on the two signals, with the route then locked.
pub(super) fn locked() -> (Session, TrainId) {
    let (mut s, train) = close_train(&two_signals(), 13, Preferred);
    assert!(lock(&mut s, cell(1, 0)).ok);
    (s, train)
}

#[test]
fn a_cancel_in_front_of_a_moving_train_is_refused_without_a_lock() {
    let (mut s, _) = close_train(&two_signals(), 13, Preferred);
    assert_eq!(cancel(&mut s, cell(1, 0)), asks_for_a_lock());
    assert_eq!(s.state().routes.len(), 1);
    assert!(s.state().locked_routes.is_empty());
    assert!(aspect(&s, 1) > 0);
}

#[test]
fn only_that_refusal_is_one_a_lock_would_turn_into_a_cancel() {
    let (mut s, _) = close_train(&two_signals(), 13, Preferred);
    assert!(cancel(&mut s, cell(1, 0)).can_lock);
    let others = [
        cancel(&mut s, cell(0, 0)),
        lock(&mut s, cell(1, 0)),
        cancel(&mut s, cell(1, 0)),
        lock(&mut s, cell(1, 0)),
    ];
    assert_eq!(others.each_ref().map(|r| r.ok), [false, true, false, false]);
    assert!(others.iter().all(|result| !result.can_lock));
}

#[test]
fn a_lock_turns_every_signal_of_the_route_red_at_once() {
    let (s, _) = locked();
    assert!(s.state().routes.is_empty());
    assert_eq!(s.state().locked_routes.len(), 1);
    assert_eq!([1, 7].map(|gx| aspect(&s, gx)), [0, 0]);
}

#[test]
fn a_lock_counts_as_a_spad_risk_and_says_where_in_the_log() {
    let (mut s, _) = close_train(&two_signals(), 13, Preferred);
    s.drain_log();
    cancel(&mut s, cell(1, 0));
    assert_eq!(s.state().counters.spad_risks, 0.0);
    lock(&mut s, cell(1, 0));
    assert_eq!(s.view().counters.spad_risks, 1.0);
    let lines = s.drain_log();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].level, LogLevel::Error);
    let risk = "ERROR: SPAD RISK: signals reset ahead of a train, route cancelled at (1, 0)";
    assert!(lines[0].text.ends_with(risk), "{}", lines[0].text);
}

#[test]
fn asking_for_a_lock_with_no_train_moving_is_an_ordinary_cancel() {
    for standing in [false, true] {
        let mut s = session(&two_signals());
        set(&mut s, 1, 13, Preferred);
        if standing {
            run(&mut s);
            s.advance(1.0);
            s.add_train(cell(0, 0), cell(1, 0));
        }
        assert_eq!(lock(&mut s, cell(1, 0)), done());
        assert!(s.state().locked_routes.is_empty());
        assert_eq!(s.state().counters.spad_risks, 0.0);
        assert!(s.drain_log().is_empty());
        set(&mut s, 1, 13, Preferred);
    }
}

#[test]
fn a_lock_holds_the_track_for_120_seconds_then_lets_it_go() {
    let (mut s, train) = locked();
    take_away(&mut s, train);
    let release_at = s.state().locked_routes[0].release_at;
    assert!((release_at - (s.state().time + 120.0)).abs() < 5e-7);
    s.advance(119.5);
    assert_eq!(s.state().locked_routes.len(), 1);
    assert!(!try_route(&mut s, cell(1, 0), cell(13, 0), Preferred).ok);
    s.advance(0.6);
    assert!(s.state().locked_routes.is_empty());
    set(&mut s, 1, 13, Preferred);
}

#[test]
fn a_lock_does_not_count_the_time_while_the_clock_is_paused() {
    let (mut s, train) = locked();
    take_away(&mut s, train);
    s.advance(60.0);
    s.handle(SimCommand::Pause);
    s.advance(600.0);
    run(&mut s);
    s.advance(30.0);
    assert_eq!(s.state().locked_routes.len(), 1);
    s.advance(31.0);
    assert!(s.state().locked_routes.is_empty());
}

#[test]
fn track_already_locked_cannot_be_locked_again() {
    let (mut s, _) = locked();
    let before = s.state().locked_routes.clone();
    let already = refused("That route is already locked.");
    for gx in [1, 5, 7] {
        assert_eq!(lock(&mut s, cell(gx, 0)), already);
        assert_eq!(cancel(&mut s, cell(gx, 0)), already);
    }
    assert_eq!(s.state().locked_routes, before);
}

#[test]
fn only_a_train_that_may_reach_the_route_before_it_can_stop_needs_a_lock() {
    struct Row {
        name: &'static str,
        map: &'static str,
        /// Preferred routes set before the train comes.
        routes: &'static [(i32, i32)],
        /// The rear and front cells of the train that moves, and of one that stands.
        moving: (i32, i32),
        standing: Option<(i32, i32)>,
        click: i32,
        asks: bool,
    }
    const FIVE: &str = "X>-->-->-->--X";
    const ONE: &str = "X---->--X";
    let row = |name, map, routes, moving, click, asks| Row {
        name,
        map,
        routes,
        moving,
        standing: None,
        click,
        asks,
    };
    let rows = [
        row("about to enter", FIVE, &[(1, 13)], (0, 1), 1, true),
        row("two signals before", FIVE, &[(1, 13)], (0, 1), 5, true),
        row("three signals before", FIVE, &[(1, 13)], (0, 1), 8, false),
        row(
            "a route that leads in",
            FIVE,
            &[(1, 4), (4, 13)],
            (0, 1),
            4,
            true,
        ),
        Row {
            standing: Some((2, 3)),
            ..row(
                "a stopped train between",
                FIVE,
                &[(1, 13)],
                (0, 1),
                4,
                false,
            )
        },
        row(
            "a red signal for a crossing",
            "X>L->--X",
            &[(1, 4), (4, 7)],
            (0, 1),
            4,
            false,
        ),
        row(
            "no route, on the cell before",
            ONE,
            &[(5, 8)],
            (2, 3),
            5,
            true,
        ),
        row("no route, further back", ONE, &[(5, 8)], (1, 2), 5, false),
        row("running away", ONE, &[(5, 8)], (4, 3), 5, false),
    ];
    for row in rows {
        let mut s = running(&line(row.map));
        for &(from, to) in row.routes {
            set(&mut s, from, to, Preferred);
            s.advance(1.0);
        }
        if let Some((rear, front)) = row.standing {
            let train_id = s.add_train(cell(rear, 0), cell(front, 0));
            s.handle(SimCommand::TakeControl { train_id });
        }
        s.add_train(cell(row.moving.0, 0), cell(row.moving.1, 0));
        s.advance(0.5);
        let expected = if row.asks { asks_for_a_lock() } else { done() };
        assert_eq!(cancel(&mut s, cell(row.click, 0)), expected, "{}", row.name);
    }
}

/// A train that has run on to the route as far as cell 3, still moving.
fn on_route(kind: RouteKind) -> (Session, TrainId) {
    let (mut s, train) = close_train(&two_signals(), 13, kind);
    while s.front_cell(train).gx != 3 {
        s.advance(0.1);
    }
    (s, train)
}

#[test]
fn a_route_with_a_train_on_it_starts_just_ahead_and_needs_a_lock_while_it_moves() {
    let (mut s, _) = on_route(Preferred);
    assert_eq!(route_gxs(&s)[0][0], 4);
    assert_eq!(cancel(&mut s, cell(4, 0)), asks_for_a_lock());
    assert!(lock(&mut s, cell(4, 0)).ok);
    assert_eq!(locked_gxs(&s)[0][0], 4);
}

#[test]
fn a_route_with_a_train_on_it_is_cancelled_outright_while_the_train_is_stopped() {
    let (mut s, train) = on_route(Preferred);
    halt(&mut s, train);
    let first = route_gxs(&s)[0][0];
    assert_eq!(cancel(&mut s, cell(first, 0)), done());
    assert!(s.state().routes.is_empty());
    assert!(s.state().locked_routes.is_empty());
}

#[test]
fn an_automatic_route_is_held_under_the_train_and_cancelled_the_same_way() {
    let (mut s, train) = on_route(Auto);
    assert_eq!(cancel(&mut s, cell(1, 0)), asks_for_a_lock());
    halt(&mut s, train);
    assert_eq!(cancel(&mut s, cell(1, 0)), done());
    assert!(s.state().routes.is_empty());
}

#[test]
fn refuses_to_cancel_from_one_signal_to_the_next_with_a_moving_train_close() {
    let mut s = session(&line("X>-->-->--X"));
    set(&mut s, 1, 10, Preferred);
    run(&mut s);
    s.add_train(cell(0, 0), cell(1, 0));
    s.advance(0.5);
    let too_close = refused(
        "A moving train is too close to cancel only as far as the next signal. Cancel from the cell after the signal to lock the rest of the route.",
    );
    assert_eq!(cancel(&mut s, cell(4, 0)), too_close);
    assert_eq!(lock(&mut s, cell(4, 0)), too_close);
    assert_eq!(cancel(&mut s, cell(5, 0)), asks_for_a_lock());
    assert_eq!(s.state().routes.len(), 1);
}

#[test]
fn locks_only_the_part_removed_and_keeps_the_rest_set_for_the_train() {
    let (mut s, _) = close_train(&two_signals(), 13, Preferred);
    assert_eq!(cancel(&mut s, cell(7, 0)), asks_for_a_lock());
    assert!(lock(&mut s, cell(7, 0)).ok);
    assert_eq!(route_gxs(&s)[0].last(), Some(&6));
    assert_eq!(locked_gxs(&s), [(7..=13).collect::<Vec<_>>()]);
    let state = s.state();
    assert_ne!(state.locked_routes[0].route.id, state.routes[0].id);
    assert_eq!(aspect(&s, 7), 0);
    assert_eq!(
        lock(&mut s, cell(7, 0)),
        refused("That route is already locked.")
    );
}

const PART_LOCKED: &str = "Part of that route is locked. Wait for the lock to end.";

#[test]
fn the_rest_of_a_part_locked_route_cannot_be_cancelled_until_the_lock_ends() {
    let (mut s, train) = close_train(&two_signals(), 13, Preferred);
    lock(&mut s, cell(7, 0));
    assert_eq!(cancel(&mut s, cell(1, 0)), refused(PART_LOCKED));
    assert_eq!(lock(&mut s, cell(1, 0)), refused(PART_LOCKED));
    take_away(&mut s, train);
    assert_eq!(cancel(&mut s, cell(1, 0)), refused(PART_LOCKED));
    s.advance(121.0);
    assert_eq!(cancel(&mut s, cell(1, 0)), done());
}

#[test]
fn a_part_locked_route_does_not_hold_any_other_route() {
    let mut s = session(&line("X>-->-->-->--X"));
    set(&mut s, 1, 7, Preferred);
    set(&mut s, 7, 13, Preferred);
    run(&mut s);
    s.add_train(cell(0, 0), cell(1, 0));
    s.advance(0.5);
    assert!(lock(&mut s, cell(5, 0)).ok);
    assert_eq!(s.state().locked_routes.len(), 1);
    assert_ne!(cancel(&mut s, cell(7, 0)), refused(PART_LOCKED));
}
