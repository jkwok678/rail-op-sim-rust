use rail_core::map::RailMap;

use crate::context::testing::Bench;
use crate::fixtures::{cell, line, passing_loop, signalled_loop};
use crate::types::RouteKind::{self, Auto, Preferred, Unrestricted};
use crate::types::{BarrierState, CommandResult, Departure};

/// Signals at 1, 7 and 13 face right and the exits are at 0 and 15, so a route
/// from 1 to the exit covers 1 to 15.
fn three_signals() -> RailMap {
    line("X>----->----->-X")
}

fn range(from: i32, to: i32) -> Vec<i32> {
    (from..=to).collect()
}

const WHOLE: &str = "That would cancel the whole route. Right-click its start to do that.";

#[test]
fn a_cut_takes_out_what_railos_would_or_says_why_not() {
    let must_end = |which| {
        format!(
            "What is left of {which} route must end at a signal. Cancel from a signal, the cell next to one, or the start."
        )
    };
    let text = |text: &str| Err(text.to_owned());
    let crossing = || line("X--L--X");
    type Row = (
        RailMap,
        RouteKind,
        (i32, i32),
        i32,
        Result<Vec<Vec<i32>>, String>,
    );
    let rows: Vec<Row> = vec![
        // The start of the route removes all of it.
        (three_signals(), Preferred, (1, 15), 1, Ok(vec![])),
        // A signal removes up to the next one, or to the end when there is none.
        (
            three_signals(),
            Preferred,
            (1, 15),
            7,
            Ok(vec![range(1, 6), range(13, 15)]),
        ),
        (
            three_signals(),
            Auto,
            (1, 15),
            7,
            Ok(vec![range(1, 6), range(13, 15)]),
        ),
        (
            three_signals(),
            Preferred,
            (1, 15),
            13,
            Ok(vec![range(1, 12)]),
        ),
        // The cell just before a signal removes from the start up to it.
        (
            three_signals(),
            Preferred,
            (1, 15),
            6,
            Ok(vec![range(7, 15)]),
        ),
        // The cell just after a signal removes from that signal to the end.
        (
            three_signals(),
            Preferred,
            (1, 15),
            8,
            Ok(vec![range(1, 6)]),
        ),
        // Any other cell is refused, except on an unrestricted route.
        (
            three_signals(),
            Preferred,
            (1, 15),
            10,
            Err(must_end("a preferred")),
        ),
        (
            three_signals(),
            Auto,
            (1, 15),
            10,
            Err(must_end("an automatic")),
        ),
        (
            three_signals(),
            Auto,
            (1, 15),
            15,
            Err(must_end("an automatic")),
        ),
        (
            three_signals(),
            Unrestricted,
            (2, 14),
            10,
            Ok(vec![range(2, 9)]),
        ),
        // An unrestricted route may not be left ending on points, but may on a crossing.
        (
            passing_loop(),
            Unrestricted,
            (1, 6),
            3,
            text("That would leave points or crossing tracks at the end of the route."),
        ),
        (crossing(), Unrestricted, (1, 5), 4, Ok(vec![range(1, 3)])),
        (crossing(), Unrestricted, (1, 5), 3, Ok(vec![range(1, 2)])),
        (three_signals(), Preferred, (1, 15), 2, text(WHOLE)),
        (three_signals(), Preferred, (1, 13), 12, text(WHOLE)),
        // The cell just before a signal wins over being, or being after, one.
        (line("X>>>-X"), Preferred, (1, 5), 2, Ok(vec![range(3, 5)])),
        (line("X>->--X"), Preferred, (1, 6), 2, Ok(vec![range(3, 6)])),
        (
            three_signals(),
            Unrestricted,
            (2, 5),
            3,
            text("That would leave only one cell of the route."),
        ),
        // The start wins over being the cell just before a signal.
        (three_signals(), Unrestricted, (6, 10), 6, Ok(vec![])),
    ];
    for (map, kind, (from, to), click, expected) in rows {
        let mut bench = Bench::on(&map);
        bench.set(from, to, kind);
        let before = bench.route_gxs();
        let result = bench.cancel(cell(click, 0), false);
        match expected {
            Ok(left) => {
                assert_eq!(result, CommandResult::done());
                assert_eq!(bench.route_gxs(), left, "{kind:?} at {click}");
            }
            Err(message) => {
                assert_eq!(result, CommandResult::refused(message));
                assert_eq!(bench.route_gxs(), before);
            }
        }
    }
}

#[test]
fn the_rear_part_keeps_the_id_and_the_front_part_gets_a_new_one() {
    let mut bench = Bench::on(&three_signals());
    bench.set(1, 15, Preferred);
    bench.cancel(cell(7, 0), false);
    bench.set(7, 13, Preferred);
    let ids = |bench: &Bench| -> Vec<String> {
        let routes = bench.state.routes.iter();
        routes.map(|route| route.id.clone()).collect()
    };
    assert_eq!(ids(&bench), ["R1", "R2", "R3"]);

    let mut bench = Bench::on(&three_signals());
    bench.set(1, 15, Preferred);
    bench.cancel(cell(6, 0), false);
    assert_eq!(ids(&bench), ["R1"]);
}

#[test]
fn a_cut_frees_the_points_in_the_part_removed_only() {
    let mut bench = Bench::on(&signalled_loop(true));
    bench.set(1, 8, Preferred);
    assert!(!bench.toggle(cell(6, 0)).ok);
    bench.cancel(cell(3, 0), false);
    assert_eq!(bench.route_gxs(), [[1, 2]]);
    assert!(bench.toggle(cell(6, 0)).ok);
    assert!(!bench.toggle(cell(2, 0)).ok);
}

#[test]
fn refuses_only_while_a_crossing_in_the_part_removed_is_moving() {
    for (tokens, to, click, expected) in [
        (
            "X>-->-L-X",
            8,
            4,
            CommandResult::refused("The level crossing on that route is still moving."),
        ),
        ("X>-L->---X", 9, 5, CommandResult::done()),
    ] {
        let mut bench = Bench::on(&line(tokens));
        bench.set(1, to, Preferred);
        bench.state.crossings[0].barriers = BarrierState::Lowering;
        assert_eq!(bench.cancel(cell(click, 0), false), expected);
    }
}

#[test]
fn a_cut_in_front_of_a_moving_train_must_be_a_lock() {
    let mut bench = Bench::on(&three_signals());
    bench.set(1, 15, Preferred);
    let train = bench.put_train(cell(0, 0), cell(1, 0));
    bench.state.trains[train].speed = 10.0;
    crate::routes::release_under(&mut bench.state, train);
    let node = bench.node(cell(7, 0));
    bench.state.aspects[node] = 2;
    assert_eq!(
        bench.cancel(cell(7, 0), false).message.as_deref(),
        Some(
            "A moving train is too close to cancel only as far as the next signal. Cancel from the cell after the signal to lock the rest of the route."
        )
    );
    let refusal = bench.cancel(cell(8, 0), false);
    assert_eq!((refusal.ok, refusal.can_lock), (false, true));
    assert_eq!(
        bench.cancel(cell(8, 0), true),
        CommandResult::done_saying("Route cancelled and locked for two minutes.")
    );
    assert_eq!(bench.route_gxs(), [range(2, 6)]);
    assert_eq!(bench.state.locked_routes[0].part_of.as_deref(), Some("R1"));
    assert_eq!(bench.state.counters.spad_risks, 1.0);
    assert_eq!(
        bench.log_texts(),
        ["06:00:00 ERROR: SPAD RISK: signals reset ahead of a train, route cancelled at (8, 0)"]
    );
    assert_eq!(
        bench.cancel(cell(2, 0), true),
        CommandResult::refused("Part of that route is locked. Wait for the lock to end.")
    );
    assert_eq!(
        bench.cancel(cell(9, 0), true),
        CommandResult::refused("That route is already locked.")
    );
}

#[test]
fn forgets_the_train_that_left_when_any_of_its_automatic_route_goes() {
    for (kind, left) in [(Auto, 0), (Preferred, 1)] {
        let mut bench = Bench::on(&three_signals());
        bench.set(1, 15, kind);
        bench.state.departures = vec![Departure {
            exit: bench.node(cell(15, 0)),
            clears_at: [0.0; 3],
        }];
        assert_eq!(bench.cancel(cell(6, 0), false), CommandResult::done());
        assert_eq!(bench.state.departures.len(), left);
    }
}
