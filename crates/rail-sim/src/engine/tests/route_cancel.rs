use super::signaller::*;
use crate::fixtures::{Session, cell, line, session};
use crate::types::BarrierState::{Down, Raising};
use crate::types::RouteKind::Preferred;
use crate::view::apply_view_changes;

/// Signals at 1, 7 and 13 face right and the exits are at 0 and 15, with one
/// route set from 1 to the exit.
fn three_signals() -> Session {
    let mut s = session(&line("X>----->----->-X"));
    set(&mut s, 1, 15, Preferred);
    s
}

#[test]
fn a_cut_turns_the_cut_signal_red_and_the_one_behind_to_a_caution() {
    for (click, red) in [(7, 7), (8, 7), (13, 13)] {
        let mut s = three_signals();
        assert_eq!(aspect(&s, red), 3);
        assert_eq!(cancel(&mut s, cell(click, 0)), done());
        assert_eq!(aspect(&s, red), 0);
    }
    let mut s = three_signals();
    assert_eq!(aspect(&s, 1), 3);
    cancel(&mut s, cell(7, 0));
    assert_eq!([1, 7, 13].map(|gx| aspect(&s, gx)), [1, 0, 3]);
    set(&mut s, 7, 13, Preferred);
    assert!(route_gxs(&s).contains(&(7..=12).collect()));
}

#[test]
fn finds_no_route_on_the_cells_a_train_has_run_on_to() {
    let mut s = running(&line("X>----->----->-X"));
    set(&mut s, 1, 15, Preferred);
    s.advance(0.6);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    while s.front_cell(train).gx < 7 {
        s.advance(1.0);
    }
    assert_eq!(s.front_cell(train), cell(7, 0));
    assert_eq!(
        cancel(&mut s, cell(7, 0)),
        refused("There is no route there.")
    );
    assert_eq!(route_gxs(&s), [(8..=15).collect::<Vec<_>>()]);
}

#[test]
fn minds_a_moving_crossing_only_in_the_part_removed() {
    let mut s = running(&line("X>-->-L-X"));
    set(&mut s, 1, 8, Preferred);
    s.advance(5.0);
    assert_eq!(
        cancel(&mut s, cell(4, 0)),
        refused("The level crossing on that route is still moving.")
    );
    s.advance(35.0);
    assert_eq!(cancel(&mut s, cell(4, 0)), done());
    s.advance(1.0);
    assert_eq!(barriers(&s), [Raising]);

    let mut s = running(&line("X>-L->---X"));
    set(&mut s, 1, 9, Preferred);
    s.advance(5.0);
    assert_eq!(cancel(&mut s, cell(5, 0)), done());
    s.advance(40.0);
    assert_eq!(barriers(&s), [Down]);
}

#[test]
fn sends_the_routes_after_a_cut_in_the_middle_from_the_rear_or_to_the_end() {
    for click in [7, 6, 8] {
        let mut s = three_signals();
        s.drain_changes();
        let mut view = s.view();
        cancel(&mut s, cell(click, 0));
        let changes = s.drain_changes();
        assert!(changes.routes.is_some());
        apply_view_changes(&mut view, changes);
        assert_eq!(view, s.view());
    }
}

#[test]
fn sends_a_route_whose_start_and_end_both_moved_but_whose_length_did_not() {
    let mut s = three_signals();
    s.drain_changes();
    let before = s.view().routes;
    s.state_mut().routes[0].segs.reverse();
    let sent = s.drain_changes().routes;
    assert!(sent.is_some_and(|routes| routes != before));
}
