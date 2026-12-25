use rail_core::timetable::Cell;

use super::signaller::*;
use crate::fixtures::{
    Session, cell, crossing_lines, line, one_way_line, passing_loop, session, signalled_loop,
};
use crate::graph::{RailIndex, node_at};
use crate::types::RouteKind::{self, Auto, Preferred, Unrestricted};
use crate::types::SimCommand;

/// Signals at 2 and 5 face right; exits at both ends.
fn two_signals() -> Session {
    session(&line("X->-->-X"))
}

fn lie(s: &Session, at: Cell) -> RailIndex {
    s.state().lies[node_at(s.graph(), at).unwrap()]
}

#[test]
fn throws_free_points_over_by_hand() {
    let mut s = session(&passing_loop());
    let RailIndex(before) = lie(&s, cell(5, 0));
    assert_eq!(throw(&mut s, cell(5, 0)), done());
    assert_eq!(lie(&s, cell(5, 0)), RailIndex(1 - before));
    assert_eq!(s.view().points.len(), 2);
}

#[test]
fn sets_preferred_and_auto_routes_to_a_signal_on_either_leg() {
    for kind in [Preferred, Auto] {
        let lies = [(cell(3, 0), false), (cell(4, 1), true)].map(|(to, over_loop)| {
            let mut s = session(&signalled_loop(true));
            assert_eq!(try_route(&mut s, cell(1, 0), to, kind), done());
            let cells = cells(&s, &s.state().routes[0].segs);
            assert_eq!(cells.contains(&cell(3, 1)), over_loop);
            lie(&s, cell(2, 0))
        });
        assert_ne!(lies[0], lies[1]);
    }
}

#[test]
fn refuses_a_via_point_behind_the_start() {
    let result = two_signals().handle(SimCommand::SetRoute {
        from: cell(2, 0),
        to: cell(5, 0),
        kind: Preferred,
        via: vec![cell(1, 0)],
    });
    assert!(!result.ok);
}

#[test]
fn shows_a_route_as_pending_while_it_sets() {
    let mut s = running(&passing_loop());
    try_route(&mut s, cell(1, 0), cell(4, 1), Unrestricted);
    for (seconds, set) in [(0.0, false), (2.0, false), (0.6, true)] {
        s.advance(seconds);
        assert_eq!(s.state().routes.len(), usize::from(set));
        assert_eq!(s.view().pending_route.is_none(), set);
    }
}

#[test]
fn cancels_a_whole_route_once() {
    let mut s = two_signals();
    set(&mut s, 2, 5, Preferred);
    assert_eq!(cancel(&mut s, cell(2, 0)), done());
    assert!(s.state().routes.is_empty());
    assert!(!cancel(&mut s, cell(2, 0)).ok);
}

/// A route with a train coming to it from the exit.
fn approached(tokens: &str, from: i32, to: i32) -> Session {
    let mut s = running(&line(tokens));
    set(&mut s, from, to, Unrestricted);
    s.advance(1.0);
    s.add_train(cell(0, 0), cell(1, 0));
    s
}

/// Runs until the first route is down to one cell, and says whether it is still there a step later.
fn stays_at_one_cell(s: &mut Session) -> bool {
    let id = s.state().routes[0].id.clone();
    let length = |s: &Session| {
        let route = s.state().routes.iter().find(|route| route.id == id);
        route.map_or(0, |route| route.segs.len())
    };
    while length(s) > 1 {
        s.advance(0.1);
    }
    assert_eq!(length(s), 1);
    s.advance(0.1);
    length(s) == 1
}

#[test]
fn a_last_cell_goes_before_the_train_reaches_it() {
    let mut s = approached("X--------X", 2, 7);
    assert!(!stays_at_one_cell(&mut s));
    let train = s.state().trains.ids()[0];
    assert_eq!(s.front_cell(train), cell(6, 0));
}

#[test]
fn a_last_cell_stays_when_it_leads_to_a_signal() {
    assert!(stays_at_one_cell(&mut approached("X------>-X", 2, 7)));
}

/// why: the barriers would rise in front of the train.
#[test]
fn a_last_cell_stays_when_it_is_a_level_crossing() {
    let mut s = approached("X-----L--X", 2, 7);
    // No route may be set to end on a crossing, but a cut can leave one that does.
    assert_eq!(cancel(&mut s, cell(7, 0)), done());
    assert!(stays_at_one_cell(&mut s));
}

#[test]
fn a_last_cell_stays_while_another_route_starts_where_it_ends() {
    let mut s = approached("X--------X", 2, 4);
    set(&mut s, 5, 8, Unrestricted);
    s.advance(1.0);
    assert_eq!(s.state().routes.len(), 2);
    assert!(stays_at_one_cell(&mut s));
}

#[test]
fn setting_every_automatic_route_clears_the_signals_at_once() {
    let mut s = session(&one_way_line("X->-->-X"));
    assert!(s.handle(SimCommand::SetAllAutoRoutes).ok);
    assert!(s.state().pending.is_none());
    assert!(aspect(&s, 2) > 0);
}

const ACROSS: (Cell, Cell) = (Cell { gx: 2, gy: 2 }, Cell { gx: 6, gy: 2 });
const DOWN: (Cell, Cell) = (Cell { gx: 4, gy: 1 }, Cell { gx: 4, gy: 4 });
const ACROSS_ENTRY: (Cell, Cell) = (Cell { gx: 0, gy: 2 }, Cell { gx: 1, gy: 2 });
const DOWN_ENTRY: (Cell, Cell) = (Cell { gx: 4, gy: 0 }, Cell { gx: 4, gy: 1 });

/// The crossing lines, with a route on each of those given.
fn crossing(flyover: bool, routes: &[(Cell, Cell)], kind: RouteKind) -> Session {
    let mut s = session(&crossing_lines(flyover));
    for &(from, to) in routes {
        assert_eq!(try_route(&mut s, from, to, kind), done());
    }
    s
}

/// Runs for two minutes, after which every train must have left.
fn run_all_off(s: &mut Session) {
    run(s);
    s.advance(120.0);
    assert!(s.state().trains.is_empty());
}

#[test]
fn leaves_the_other_levels_route_set_while_a_train_crosses_a_flyover() {
    for kind in [Preferred, Auto] {
        for (other, own, entry) in [(DOWN, ACROSS, ACROSS_ENTRY), (ACROSS, DOWN, DOWN_ENTRY)] {
            let mut s = crossing(true, &[other, own], kind);
            s.add_train(entry.0, entry.1);
            run_all_off(&mut s);
            assert!(route_starts(&s).contains(&other.0), "{kind:?} {own:?}");
        }
    }
}

#[test]
fn does_not_put_a_signal_back_in_front_of_a_train_on_the_other_level() {
    let mut s = crossing(true, &[ACROSS, DOWN], Preferred);
    s.add_train(DOWN_ENTRY.0, DOWN_ENTRY.1);
    run(&mut s);
    // A second behind, so this train is too close to its signal to stop when the first reaches the flyover.
    s.advance(1.0);
    s.add_train(ACROSS_ENTRY.0, ACROSS_ENTRY.1);
    run_all_off(&mut s);
    assert_eq!(s.state().counters.spads, 0.0);
}

#[test]
fn cancels_only_the_route_on_its_own_level_when_entered_from_the_wrong_end() {
    let mut s = crossing(true, &[DOWN], Preferred);
    let across = try_route(&mut s, cell(2, 2), cell(5, 2), Unrestricted);
    assert_eq!(across, done());
    s.add_train(cell(6, 2), cell(5, 2));
    run_all_off(&mut s);
    assert_eq!(route_starts(&s), [DOWN.0]);
}

#[test]
fn still_cancels_a_route_cut_across_on_a_level_crossover() {
    let mut s = crossing(false, &[ACROSS], Preferred);
    s.add_train(cell(4, 4), cell(4, 3));
    run_all_off(&mut s);
    assert!(s.state().routes.is_empty());
}

#[test]
fn will_not_cancel_a_route_from_a_flyover_even_with_one_left_on_it() {
    let over = cell(4, 2);
    let mut s = crossing(true, &[DOWN, ACROSS], Preferred);
    let refusal =
        refused("A route cannot be cancelled from a flyover. Cancel it from elsewhere along it.");
    assert_eq!(cancel(&mut s, over), refusal);
    assert_eq!(s.state().routes.len(), 2);
    assert_eq!(cancel(&mut s, ACROSS.0), done());
    assert_eq!(route_starts(&s), [DOWN.0]);
    assert_eq!(cancel(&mut s, over), refusal);
    assert_eq!(cancel(&mut s, DOWN.0), done());
    assert!(s.state().routes.is_empty());
}
