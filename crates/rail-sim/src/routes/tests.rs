use rail_core::map::RailMap;
use rail_core::timetable::Cell;

use super::*;
use crate::chances::ByLevel;
use crate::context::testing::Bench;
use crate::disruptions::DisruptionLevel;
use crate::fixtures::{
    cell, crossed_diagonals, crossing_lines, crossover_points, line, linked_line, one_way_line,
    passing_loop, signalled_loop, track_at,
};
use crate::graph::{NodeId, RailIndex};
use crate::types::RouteKind::{Auto, Preferred, Unrestricted};
use crate::types::{BarrierState, Failure, RunState};

/// Signals at 2 and 5 face right; exits at both ends.
fn two_signals() -> Bench {
    Bench::on(&line("X->-->-X"))
}

fn refused(message: &str) -> CommandResult {
    CommandResult::refused(message)
}

fn done() -> CommandResult {
    CommandResult::done()
}

#[test]
fn sets_a_route_up_to_and_not_onto_a_signal_or_onto_an_exit() {
    for (from, to, kind, expected) in [
        (2, 5, Preferred, vec![2, 3, 4]),
        (5, 7, Auto, vec![5, 6, 7]),
        (0, 2, Preferred, vec![0, 1]),
        (2, 7, Preferred, vec![2, 3, 4, 5, 6, 7]),
        (6, 1, Unrestricted, vec![6, 5, 4, 3, 2, 1]),
    ] {
        let mut bench = two_signals();
        bench.set(from, to, kind);
        assert_eq!(bench.route_gxs(), [expected]);
    }
}

#[test]
fn refuses_a_start_or_a_direction_the_kind_does_not_allow() {
    let mut bench = two_signals();
    let start = check_route_start(&bench.graph, &bench.state, cell(3, 0), Preferred);
    assert_eq!(
        start,
        refused("A route must start at a signal, buffers or an exit.")
    );
    let back = bench.route(cell(5, 0), cell(0, 0), Preferred, &[]);
    assert_eq!(
        back,
        refused(
            "No route that way: it must follow preferred directions to a signal, buffers or an exit."
        )
    );
}

#[test]
fn will_not_let_routes_share_a_rail() {
    let mut bench = two_signals();
    bench.set(1, 4, Unrestricted);
    assert!(!bench.route(cell(6, 0), cell(3, 0), Unrestricted, &[]).ok);
}

#[test]
fn refuses_an_automatic_route_into_buffers_or_over_a_level_crossing() {
    let mut bench = Bench::on(&line("X->-]"));
    assert!(!bench.route(cell(2, 0), cell(4, 0), Auto, &[]).ok);
    bench.set(2, 4, Preferred);

    let mut bench = Bench::on(&line("X>-L-X"));
    assert_eq!(
        bench.route(cell(1, 0), cell(5, 0), Auto, &[]),
        refused("An automatic signals route cannot pass over a level crossing.")
    );
    bench.state.crossings[0].barriers = BarrierState::Raising;
    assert_eq!(
        bench.route(cell(1, 0), cell(5, 0), Preferred, &[]),
        refused(
            "A level crossing on that route is still moving. Try again when its barriers stop."
        )
    );
}

#[test]
fn sets_the_points_a_route_needs_and_locks_them() {
    let mut bench = Bench::on(&passing_loop());
    let points = bench.node(cell(2, 0));
    let main = bench.state.lies[points];
    assert_eq!(
        bench.route(cell(1, 0), cell(4, 1), Unrestricted, &[]),
        done()
    );
    assert_ne!(bench.state.lies[points], main);
    assert_eq!(
        bench.toggle(cell(2, 0)),
        refused("Those points are locked by a route.")
    );
    assert_eq!(bench.toggle(cell(5, 0)), done());
    assert_eq!(bench.toggle(cell(1, 0)), refused("Those are not points."));
}

#[test]
fn does_not_take_the_two_ends_of_a_loop_for_a_crossover() {
    let mut bench = Bench::on(&passing_loop());
    let before = bench.state.lies.clone();
    bench.toggle(cell(2, 0));
    let pairs = before.0.iter().zip(&bench.state.lies.0);
    assert_eq!(pairs.filter(|(a, b)| a != b).count(), 1);
}

/// Whether the points of the crossover's lower and upper ends lie for the diverging leg.
fn crossover_lies(bench: &Bench) -> [bool; 2] {
    [cell(2, 0), cell(3, 1)].map(|at| {
        let node = bench.node(at);
        is_diverging(&bench.graph[node], bench.state.lies[node])
    })
}

#[test]
fn throws_both_ends_of_a_crossover_together_unless_they_lie_differently() {
    let mut bench = Bench::on(&crossover_points());
    assert_eq!(crossover_lies(&bench), [false, false]);
    bench.toggle(cell(2, 0));
    assert_eq!(crossover_lies(&bench), [true, true]);
    bench.toggle(cell(3, 1));
    assert_eq!(crossover_lies(&bench), [false, false]);
    bench.toggle(cell(2, 0));
    // A route along the lower line throws its own end back, and leaves the other.
    bench.set(1, 5, Preferred);
    bench.cancel(cell(1, 0), false);
    assert_eq!(crossover_lies(&bench), [false, true]);
    bench.toggle(cell(3, 1));
    assert_eq!(crossover_lies(&bench), [false, false]);
}

#[test]
fn will_not_throw_a_crossover_while_its_other_end_is_locked_or_occupied() {
    let mut locked = Bench::on(&crossover_points());
    locked.route(cell(1, 1), cell(5, 1), Preferred, &[]);
    assert_eq!(
        locked.toggle(cell(2, 0)),
        refused("The other end of that crossover is locked by a route.")
    );
    let mut occupied = Bench::on(&crossover_points());
    occupied.put_train(cell(2, 1), cell(3, 1));
    assert_eq!(
        occupied.toggle(cell(2, 0)),
        refused("A train is on the other end of that crossover.")
    );
}

#[test]
fn takes_the_loop_when_the_main_line_is_held_or_longer() {
    let mut held = Bench::on(&passing_loop());
    held.set(3, 4, Unrestricted);
    held.set(0, 7, Preferred);
    assert!(held.route_cells()[1].contains(&(3, 1)));

    let mut map = passing_loop();
    for gx in [3, 4] {
        map.set_main_length(track_at(&map, gx, 0), 1000.0);
    }
    let mut longer = Bench::on(&map);
    longer.set(0, 7, Preferred);
    assert!(longer.route_cells()[0].contains(&(3, 1)));
}

#[test]
fn runs_straight_rather_than_round_a_loop_as_short_even_if_points_must_move() {
    for thrown in [false, true] {
        for (from, to, kind) in [
            (0, 7, Preferred),
            (7, 0, Preferred),
            (1, 6, Unrestricted),
            (6, 1, Unrestricted),
        ] {
            let mut bench = Bench::on(&passing_loop());
            let main = bench.state.lies.clone();
            if thrown {
                bench.toggle(cell(2, 0));
            }
            bench.set(from, to, kind);
            assert!(bench.route_cells()[0].iter().all(|&(_, gy)| gy == 0));
            assert_eq!(bench.state.lies, main);
        }
    }
}

#[test]
fn routes_over_either_leg_of_facing_points_however_they_lay() {
    for thrown in [false, true] {
        let lies = [cell(4, 0), cell(4, 1)].map(|to| {
            let mut bench = Bench::on(&passing_loop());
            if thrown {
                bench.toggle(cell(2, 0));
            }
            assert_eq!(bench.route(cell(1, 0), to, Unrestricted, &[]), done());
            bench.state.lies[bench.node(cell(2, 0))]
        });
        assert_ne!(lies[0], lies[1]);
    }
}

#[test]
fn needs_a_preferred_direction_over_a_leg_except_when_unrestricted() {
    let to = cell(4, 1);
    for kind in [Preferred, Auto] {
        let mut bench = Bench::on(&signalled_loop(true));
        assert_eq!(bench.route(cell(1, 0), to, kind, &[]), done());
        assert!(bench.route_cells()[0].contains(&(3, 1)));
    }
    let mut bench = Bench::on(&signalled_loop(false));
    assert!(!bench.route(cell(1, 0), to, Preferred, &[]).ok);
    assert_eq!(bench.route(cell(1, 0), to, Unrestricted, &[]), done());
}

#[test]
fn holds_a_route_pending_while_it_sets_longer_when_points_move() {
    for (to, speed, delay) in [
        (cell(4, 1), 1.0, 2.5),
        (cell(4, 0), 4.0, 0.5),
        (cell(4, 1), 0.5, 1.25),
    ] {
        let mut bench = Bench::on(&passing_loop());
        bench.state.run = RunState::Running;
        bench.state.speed = speed;
        bench.route(cell(1, 0), to, Unrestricted, &[]);
        assert_eq!(
            bench.route(cell(1, 0), to, Unrestricted, &[]),
            refused("Wait for the last route to finish setting.")
        );
        bench.state.time += delay - 0.1;
        commit_pending_route(&bench.graph, &mut bench.state);
        assert!(bench.state.routes.is_empty() && bench.state.pending.is_some());
        bench.state.time += 0.1;
        commit_pending_route(&bench.graph, &mut bench.state);
        assert!(bench.state.routes.len() == 1 && bench.state.pending.is_none());
    }
}

#[test]
fn sets_nothing_while_paused() {
    let mut bench = Bench::on(&one_way_line("X->-->-X"));
    bench.state.run = RunState::Paused;
    let paused = refused("Routes cannot be set while paused.");
    assert_eq!(bench.route(cell(2, 0), cell(5, 0), Preferred, &[]), paused);
    assert_eq!(set_all_auto_routes(&bench.graph, &mut bench.state), paused);
}

fn set_all(map: &RailMap) -> (CommandResult, Bench) {
    let mut bench = Bench::on(map);
    (set_all_auto_routes(&bench.graph, &mut bench.state), bench)
}

#[test]
fn sets_every_plain_section_each_stopping_short_of_the_next_signal() {
    let (result, mut bench) = set_all(&one_way_line("X->-->-X"));
    assert_eq!(
        result,
        CommandResult::done_saying("Set 3 automatic routes.")
    );
    assert!(bench.state.routes.iter().all(|route| route.kind == Auto));
    assert_eq!(
        bench.route_gxs(),
        [vec![0, 1], vec![2, 3, 4], vec![5, 6, 7]]
    );
    assert_eq!(
        set_all_auto_routes(&bench.graph, &mut bench.state),
        refused("No automatic routes left to set.")
    );
}

#[test]
fn leaves_doubtful_sections_to_the_signaller() {
    assert_eq!(set_all(&one_way_line("X->-]")).1.route_gxs(), [[0, 1]]);
    assert!(!set_all(&line("X->-->-X")).0.ok);
    assert!(!set_all(&passing_loop()).0.ok);
    let (result, bench) = set_all(&crossed_diagonals(false));
    assert_eq!(
        result,
        CommandResult::done_saying("Set 2 automatic routes.")
    );
    let starts: Vec<_> = bench.route_cells().iter().map(|cells| cells[0]).collect();
    assert_eq!(starts, [(0, 0), (6, 0)]);
}

#[test]
fn skips_a_section_a_route_or_a_train_already_holds() {
    let mut bench = Bench::on(&one_way_line("X->-->-X"));
    bench.set(2, 5, Preferred);
    bench.put_train(cell(6, 0), cell(7, 0));
    assert_eq!(
        set_all_auto_routes(&bench.graph, &mut bench.state),
        CommandResult::done_saying("Set 1 automatic route.")
    );
    assert_eq!(bench.route_gxs(), [vec![2, 3, 4], vec![0, 1]]);
}

#[test]
fn carries_a_section_on_through_linked_tracks_only_when_paired_and_free() {
    let first = vec![(0, 0), (1, 0)];
    let last = vec![(2, 3), (3, 3), (4, 3)];
    let hop = vec![(2, 0), (3, 0), (4, 0), (0, 3), (1, 3)];
    assert_eq!(
        set_all(&linked_line(true)).1.route_cells(),
        [first.clone(), hop, last.clone()]
    );
    assert_eq!(
        set_all(&linked_line(false)).1.route_cells(),
        [first.clone(), last.clone()]
    );
    let mut bench = Bench::on(&linked_line(true));
    bench.put_train(cell(0, 3), cell(1, 3));
    set_all_auto_routes(&bench.graph, &mut bench.state);
    assert_eq!(bench.route_cells(), [first, last]);
}

#[test]
fn runs_past_a_signal_only_when_the_section_beyond_is_free() {
    let four_signals = || Bench::on(&line("X->->->->-X"));
    for kind in [Preferred, Auto] {
        let mut bench = four_signals();
        bench.set(2, 6, kind);
        assert_eq!(bench.route_gxs(), [[2, 3, 4, 5]]);
    }
    let mut occupied = four_signals();
    occupied.put_train(cell(4, 0), cell(5, 0));
    assert!(!occupied.route(cell(2, 0), cell(6, 0), Preferred, &[]).ok);
    let mut held = four_signals();
    held.set(4, 6, Preferred);
    assert!(!held.route(cell(2, 0), cell(6, 0), Preferred, &[]).ok);
    held.set(2, 4, Preferred);
    assert_eq!(held.route_gxs(), [[4, 5], [2, 3]]);
}

const NOT_IN_TURN: &str =
    "No route through those via points: it must follow preferred directions through each in turn.";
const TWICE: &str = "No route through those via points without running over the same track twice.";
const SAME: &str =
    "Each via point must be a different track from the start, the end and each other.";

#[test]
fn passes_every_via_point_in_the_order_given() {
    let through = |via: &[Cell], kind| {
        let mut bench = Bench::on(&passing_loop());
        let result = bench.route(cell(0, 0), cell(7, 0), kind, via);
        (result, bench.route_cells())
    };
    assert!(!through(&[], Preferred).1[0].contains(&(3, 1)));
    let round = [
        (0, 0),
        (1, 0),
        (2, 0),
        (3, 1),
        (4, 1),
        (5, 0),
        (6, 0),
        (7, 0),
    ];
    for via in [&[cell(3, 1)][..], &[cell(3, 1), cell(4, 1)]] {
        assert_eq!(through(via, Preferred), (done(), vec![round.to_vec()]));
    }
    for (via, kind, message) in [
        (vec![cell(4, 1), cell(3, 1)], Preferred, NOT_IN_TURN),
        (vec![cell(4, 1), cell(1, 0)], Unrestricted, TWICE),
        (vec![cell(0, 0)], Preferred, SAME),
        (vec![cell(7, 0)], Preferred, SAME),
        (
            vec![cell(3, 3)],
            Preferred,
            "There is no track at that via point.",
        ),
    ] {
        assert_eq!(through(&via, kind), (refused(message), Vec::new()));
    }
}

#[test]
fn refuses_a_route_across_a_crossed_corner() {
    let rising = (cell(2, 0), cell(6, 1));
    let falling = (cell(5, 0), cell(0, 1));
    let across = refused("That route crosses track held by another route or a train.");
    for (first, second) in [(rising, falling), (falling, rising)] {
        let mut bench = Bench::on(&crossed_diagonals(false));
        assert_eq!(bench.route(first.0, first.1, Preferred, &[]), done());
        assert_eq!(bench.route(second.0, second.1, Preferred, &[]), across);
        bench.cancel(first.0, false);
        assert_eq!(bench.route(second.0, second.1, Preferred, &[]), done());
    }

    let mut bench = Bench::on(&crossed_diagonals(false));
    bench.route(rising.0, rising.1, Preferred, &[]);
    assert_eq!(
        bench.route(cell(4, 0), cell(0, 1), Unrestricted, &[]),
        refused("There is a route over the track that crosses there.")
    );

    let mut bench = Bench::on(&crossed_diagonals(false));
    bench.put_train(cell(4, 0), cell(3, 1));
    assert_eq!(bench.route(rising.0, rising.1, Preferred, &[]), across);
    assert_eq!(
        check_route_start(&bench.graph, &bench.state, cell(3, 0), Unrestricted),
        refused("There is a train on the track that crosses there.")
    );
}

#[test]
fn lets_two_routes_meet_on_the_same_diagonal() {
    let mut bench = Bench::on(&crossed_diagonals(false));
    for (from, to) in [(cell(0, 0), cell(3, 0)), (cell(4, 1), cell(6, 1))] {
        assert_eq!(bench.route(from, to, Unrestricted, &[]), done());
    }
}

#[test]
fn gives_up_a_route_when_a_train_reaches_its_corner_while_it_is_setting() {
    let mut bench = Bench::on(&crossed_diagonals(false));
    bench.state.run = RunState::Running;
    bench.route(cell(2, 0), cell(6, 1), Preferred, &[]);
    bench.put_train(cell(4, 0), cell(3, 1));
    bench.state.time += 1.0;
    commit_pending_route(&bench.graph, &mut bench.state);
    assert!(bench.state.pending.is_none() && bench.state.routes.is_empty());
}

#[test]
fn cancels_a_route_run_across_or_entered_the_wrong_way_and_no_other() {
    let mut bench = Bench::on(&crossed_diagonals(false));
    bench.route(cell(2, 0), cell(6, 1), Preferred, &[]);
    let train = bench.put_train(cell(4, 0), cell(3, 1));
    let front = bench.state.trains[train].segs[1];
    assert!(cancel_fouled_routes(&bench.graph, &mut bench.state, front));
    assert!(bench.state.routes.is_empty());

    let mut bench = Bench::on(&crossing_lines(true));
    bench.route(cell(4, 1), cell(4, 4), Preferred, &[]);
    bench.route(cell(2, 2), cell(5, 2), Unrestricted, &[]);
    let train = bench.put_train(cell(6, 2), cell(5, 2));
    let [rear, front] = bench.state.trains[train].segs[..] else {
        panic!("the train is on two cells");
    };
    let cancelled = cancel_on_wrong_entry(&bench.graph, &mut bench.state, front, Some(rear));
    assert_eq!(cancelled.map(|route| route.id).as_deref(), Some("R2"));
    assert_eq!(bench.route_cells()[0][0], (4, 1));
    assert_eq!(bench.state.routes.len(), 1);
}

#[test]
fn gives_a_route_back_under_a_train_and_from_one_that_turns_round() {
    let mut bench = Bench::on(&line("X----->--X"));
    bench.set(1, 8, Unrestricted);
    let train = bench.put_train(cell(1, 0), cell(2, 0));
    release_under(&mut bench.state, train);
    assert_eq!(bench.route_gxs(), [[3, 4, 5, 6, 7, 8]]);
    release_on_reversal(&bench.graph, &mut bench.state, train);
    assert_eq!(bench.route_gxs(), [[6, 7, 8]]);
    release_on_reversal(&bench.graph, &mut bench.state, train);
    assert_eq!(bench.route_gxs(), [[6, 7, 8]]);
}

#[test]
fn drops_a_route_of_one_cell_unless_it_leads_on() {
    for (tokens, only, stays) in [
        ("X--------X", 7, false),
        ("X------->X", 7, true),
        ("X------L-X", 7, true),
    ] {
        let mut bench = Bench::on(&line(tokens));
        bench.set(only - 1, only + 1, Unrestricted);
        let route = &mut bench.state.routes[0];
        route.segs.remove(0);
        route.segs.truncate(1);
        drop_single_cells(&bench.graph, &mut bench.state);
        assert_eq!(bench.state.routes.len(), usize::from(stays), "{tokens}");
    }

    let mut joined = Bench::on(&line("X--------X"));
    joined.set(3, 4, Unrestricted);
    joined.set(5, 8, Unrestricted);
    joined.state.routes[0].segs.remove(0);
    drop_single_cells(&joined.graph, &mut joined.state);
    assert_eq!(joined.route_gxs(), [vec![4], vec![5, 6, 7, 8]]);
}

fn always() -> ByLevel {
    ByLevel {
        minor: 1.0,
        moderate: 1.0,
        major: 1.0,
    }
}

fn never() -> ByLevel {
    ByLevel {
        minor: 1e15,
        moderate: 1e15,
        major: 1e15,
    }
}

fn failing(map: &RailMap, signal: ByLevel, points: ByLevel) -> Bench {
    let mut bench = Bench::on(map);
    bench.state.failure_mode = DisruptionLevel::Major;
    bench.chances.signal = signal;
    bench.chances.points = points;
    bench
}

fn failed_at(bench: &Bench) -> Vec<Cell> {
    let failures = bench.state.failures.iter();
    failures.map(|f| bench.graph[f.node].cell).collect()
}

#[test]
fn a_signal_that_fails_as_a_route_is_set_stops_it() {
    let map = one_way_line("X->->->->-X");
    for (from, to, kind, expected) in [
        (2, 4, Preferred, Some(2)),
        (2, 8, Preferred, Some(6)),
        (2, 10, Preferred, Some(6)),
        (1, 7, Unrestricted, Some(4)),
        (8, 10, Preferred, None),
    ] {
        let mut bench = failing(&map, always(), never());
        let result = bench.route(cell(from, 0), cell(to, 0), kind, &[]);
        let failed: Vec<_> = expected.map(|gx| cell(gx, 0)).into_iter().collect();
        assert_eq!(failed_at(&bench), failed);
        assert_eq!(
            (result.ok, result.announced),
            match expected {
                Some(_) => (false, true),
                None => (true, false),
            }
        );
        assert_eq!(bench.state.routes.len(), usize::from(result.ok));
        let messages: Vec<_> = result.message.iter().map(String::as_str).collect();
        assert_eq!(bench.message_texts(), messages);
    }
}

#[test]
fn signals_roll_before_the_points_which_then_do_not() {
    for (signal, gx) in [(always(), 1), (never(), 2)] {
        let mut bench = failing(&signalled_loop(true), signal, always());
        bench.route(cell(1, 0), cell(4, 1), Preferred, &[]);
        assert_eq!(failed_at(&bench), [cell(gx, 0)]);
    }
}

#[test]
fn nothing_rolls_for_a_refused_route_or_for_all_automatic_routes() {
    let mut bench = failing(&one_way_line("X->->->->-X"), always(), always());
    let before = bench.state.random;
    assert!(!bench.route(cell(4, 0), cell(2, 0), Preferred, &[]).ok);
    assert!(set_all_auto_routes(&bench.graph, &mut bench.state).ok);
    assert_eq!(bench.state.random, before);
}

#[test]
fn both_ends_of_a_crossover_may_fail_at_once() {
    let mut bench = failing(&crossover_points(), never(), always());
    let before = bench.state.lies.clone();
    let result = bench.toggle(cell(2, 0));
    assert_eq!(
        result.message.as_deref(),
        Some("Points at (2, 0) failed during an attempt to change manually.")
    );
    assert_eq!(failed_at(&bench), [cell(2, 0), cell(3, 1)]);
    assert_eq!(bench.state.lies, before);
    assert_eq!(
        bench.toggle(cell(2, 0)),
        refused("Points failed, unable to change.")
    );
}

fn break_at(bench: &mut Bench, node: NodeId) {
    let at = bench.state.time;
    bench.state.failures.push(Failure {
        node,
        failed_at: at,
        repair_at: at + 3600.0,
    });
}

#[test]
fn a_route_goes_round_failed_points_only_as_they_lie() {
    let mut bench = Bench::on(&passing_loop());
    let points = bench.node(cell(2, 0));
    break_at(&mut bench, points);
    assert_eq!(
        bench.route(cell(1, 0), cell(4, 1), Unrestricted, &[]),
        refused("Points on that route have failed.")
    );
    let RailIndex(lie) = bench.state.lies[points];
    bench.state.lies[points] = RailIndex(1 - lie);
    bench.set(1, 6, Unrestricted);
    assert!(bench.route_cells()[0].contains(&(3, 1)));
}
