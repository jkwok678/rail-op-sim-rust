//! A train turned round by the signaller, and the route it leaves behind.

use crate::fixtures::*;
use crate::types::SimCommand::*;
use crate::types::{RouteKind, TrainId};

#[test]
fn a_train_turns_round_only_when_standing_under_signaller_control() {
    let mut s = session(&line("X----X"));
    let train_id = s.add_train(cell(2, 0), cell(3, 0));
    s.order(Run);
    let control = "Take signaller control before changing direction.";
    s.refused(ChangeDirection { train_id }, control);

    s.take_control(train_id);
    s.order(MoveForwards { train_id });
    s.advance(2.0);
    assert!(s.train(train_id).speed > 0.0);
    let moving = "Train must be stopped before changing direction.";
    s.refused(ChangeDirection { train_id }, moving);

    s.order(Stop { train_id });
    s.advance(25.0);
    assert_eq!(s.train(train_id).speed, 0.0);
    let faces = |s: &Session| s.train(train_id).segs.last().unwrap().exit;
    let before = faces(&s);
    s.order(ChangeDirection { train_id });
    assert_ne!(faces(&s), before);
}

/// The cells of each route, along row 0.
fn route_cells(s: &Session) -> Vec<Vec<i32>> {
    let routes = s.view().routes;
    let cells = routes.iter().map(|r| r.segs.iter().map(|s| s.gx).collect());
    cells.collect()
}

fn with_route(tokens: &str, from: i32, to: i32, kind: RouteKind) -> Session {
    let mut s = session(&line(tokens));
    s.set_route(from, to, kind);
    s
}

fn turn_round(s: &mut Session, train_id: TrainId) {
    s.take_control(train_id);
    s.order(ChangeDirection { train_id });
}

fn aspect(s: &Session, gx: i32) -> i32 {
    let signals = s.view().signals;
    signals.iter().find(|s| s.gx == gx).unwrap().aspect
}

#[test]
fn a_route_loses_what_was_left_ahead_of_the_train() {
    for kind in [RouteKind::Preferred, RouteKind::Unrestricted] {
        let mut s = with_route("X->--<-]", 2, 7, kind);
        let train = s.add_train(cell(3, 0), cell(4, 0));
        assert_eq!(route_cells(&s), [[5, 6, 7]]);
        turn_round(&mut s, train);
        assert!(route_cells(&s).is_empty(), "{kind:?}");
    }
}

#[test]
fn an_automatic_route_stays_set() {
    let mut s = with_route("X->---X", 2, 6, RouteKind::Auto);
    let train = s.add_train(cell(3, 0), cell(4, 0));
    turn_round(&mut s, train);
    assert_eq!(route_cells(&s), [[2, 3, 4, 5, 6]]);
}

#[test]
fn the_part_from_the_next_signal_on_stays_and_that_signal_stays_clear() {
    let mut s = with_route("X->----->-X", 2, 10, RouteKind::Preferred);
    let train = s.add_train(cell(3, 0), cell(4, 0));
    assert_eq!(route_cells(&s), [[5, 6, 7, 8, 9, 10]]);
    turn_round(&mut s, train);
    assert_eq!(route_cells(&s), [[8, 9, 10]]);
    assert_eq!(aspect(&s, 8), 3);
}

#[test]
fn a_route_from_the_signal_the_train_waited_at_stays() {
    let mut s = with_route("X-->--X", 3, 6, RouteKind::Preferred);
    let train = s.add_train(cell(1, 0), cell(2, 0));
    turn_round(&mut s, train);
    assert_eq!(route_cells(&s), [[3, 4, 5, 6]]);
}

#[test]
fn a_route_a_train_ahead_still_uses_stays() {
    let mut s = with_route("X->----->-X", 2, 10, RouteKind::Preferred);
    let rear = s.add_train(cell(2, 0), cell(3, 0));
    s.take_control(rear);
    s.add_train(cell(5, 0), cell(6, 0));
    s.order(ChangeDirection { train_id: rear });
    assert_eq!(route_cells(&s), [[7, 8, 9, 10]]);
    assert_eq!(aspect(&s, 8), 3);
}
