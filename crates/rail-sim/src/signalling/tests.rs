use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use proptest::sample::{Index, subsequence};

use super::*;
use crate::context::testing::Bench;
use crate::fixtures::{cell, line, one_way_line, signalled_loop};
use crate::invariants::reference_aspects;
use crate::scenarios::cases;
use crate::types::RouteKind::{Auto, Preferred, Unrestricted};
use crate::types::{BarrierState, Failure};

fn aspects(bench: &Bench, gxs: &[i32]) -> Vec<i32> {
    let aspects = compute_aspects(&bench.graph, &bench.state, |_, _| false);
    gxs.iter()
        .map(|&gx| aspects[bench.node(cell(gx, 0))])
        .collect()
}

fn with_routes(tokens: &str, sections: &[(i32, i32)], kind: RouteKind) -> Bench {
    let mut bench = Bench::on(&line(tokens));
    for &(from, to) in sections {
        bench.set(from, to, kind);
    }
    bench
}

#[test]
fn a_signal_steps_up_from_the_one_ahead() {
    let four = "X->->->->-X";
    let six = "X->->->->->->-X";
    let hops = |from: i32, to: i32| -> Vec<(i32, i32)> {
        (from..to).step_by(2).map(|gx| (gx, gx + 2)).collect()
    };
    type Row = (&'static str, Vec<(i32, i32)>, RouteKind, &'static [i32]);
    let rows: [Row; 14] = [
        (four, vec![], Preferred, &[0, 0, 0, 0]),
        (four, hops(2, 4), Preferred, &[1, 0, 0, 0]),
        (four, hops(2, 8), Auto, &[3, 2, 1, 0]),
        (four, hops(2, 10), Auto, &[3, 3, 3, 3]),
        (four, vec![(2, 6)], Preferred, &[2, 1, 0, 0]),
        (six, hops(2, 12), Auto, &[3, 3, 3, 2, 1, 0]),
        (six, hops(2, 14), Auto, &[3, 3, 3, 3, 3, 3]),
        ("X->-]", vec![(2, 4)], Preferred, &[1]),
        ("X->---->-X", vec![(1, 4)], Unrestricted, &[0]),
        ("X->-s->-X", hops(2, 4), Preferred, &[1, 0, 0]),
        ("X->-s->-X", hops(2, 6), Preferred, &[1, 1, 0]),
        ("X->->->-X", hops(2, 6), Preferred, &[2, 1, 0]),
        ("X->-s-s->->-X", vec![(2, 10)], Preferred, &[2, 2, 2, 1, 0]),
        ("X->-s-s-s-s-s->->-X", hops(2, 18), Preferred, &[3; 8]),
    ];
    for (tokens, sections, kind, expected) in rows {
        let bench = with_routes(tokens, &sections, kind);
        let gxs: Vec<i32> = (2..).step_by(2).take(expected.len()).collect();
        assert_eq!(aspects(&bench, &gxs), expected, "{tokens} {sections:?}");
    }
}

/// Seconds until the last signal clears behind a train that leaves at `exit`.
fn first_clears(mut bench: Bench, exit: i32, speed: f64) -> f64 {
    let last = *bench.state.routes.last().unwrap().segs.last().unwrap();
    assert_eq!(last.node, bench.node(cell(exit, 0)));
    record_departure(&bench.graph, &mut bench.state, last, speed);
    record_departure(&bench.graph, &mut bench.state, last, speed);
    let [departure] = &bench.state.departures[..] else {
        panic!("one departure is kept for each exit");
    };
    departure.clears_at[0] - bench.state.time
}

#[test]
fn a_departure_is_measured_from_the_last_signal_or_points() {
    let on = |map, sections: &[(i32, i32)]| {
        let mut bench = Bench::on(&map);
        for &(from, to) in sections {
            bench.set(from, to, Auto);
        }
        bench
    };
    let three = || one_way_line("X->->->-X");
    assert_eq!(first_clears(on(three(), &[(6, 8)]), 8, 20.0), 45.0);
    assert_eq!(first_clears(on(three(), &[(2, 8)]), 8, 20.0), 45.0);
    assert_eq!(first_clears(on(three(), &[(6, 8)]), 8, 20.0 / 3.6), 60.0);
    let long = one_way_line("X->--------------X");
    assert_eq!(first_clears(on(long, &[(2, 17)]), 17, 20.0), 5.0);
    let points = on(signalled_loop(true), &[(3, 8)]);
    assert_eq!(first_clears(points, 8, 20.0), 45.0);
}

#[test]
fn an_automatic_route_waits_for_the_train_that_left_and_others_do_not() {
    for (kind, expected) in [(Auto, [0, 1, 2, 3]), (Preferred, [3; 4])] {
        let mut bench = with_routes("X->-X", &[(2, 4)], kind);
        let start = bench.state.time;
        bench.state.departures.push(Departure {
            exit: bench.node(cell(4, 0)),
            clears_at: [start + 10.0, start + 20.0, start + 30.0],
        });
        let seen = [0.0, 10.0, 20.0, 30.0].map(|seconds| {
            bench.state.time = start + seconds;
            aspects(&bench, &[2])[0]
        });
        assert_eq!(seen, expected);
    }
    let mut preferred = with_routes("X->-X", &[(2, 4)], Preferred);
    let last = *preferred.state.routes[0].segs.last().unwrap();
    record_departure(&preferred.graph, &mut preferred.state, last, 20.0);
    assert!(preferred.state.departures.is_empty());
}

/// Seven signals at the even cells from 2, the third and sixth on the ground, with a crossing between the fourth and the fifth.
const LINE: &str = "X->->-s->L>-s->-X";
const SIGNALS: [i32; 7] = [2, 4, 6, 8, 10, 12, 14];

/// Joins a route to the one behind it where asked, so some routes run through signals.
fn join(routes: &[Route], joins: &[bool]) -> Vec<Route> {
    let mut joined: Vec<Route> = Vec::new();
    for (route, &join) in routes.iter().zip(joins) {
        match joined.last_mut().filter(|_| join) {
            Some(behind) => behind.segs.extend(&route.segs),
            None => joined.push(route.clone()),
        }
    }
    joined
}

proptest! {
    #![proptest_config(cases(300))]

    #[test]
    fn matches_the_reference_for_any_routes_trains_barriers_and_failed_signals(
        joins in vec(any::<bool>(), 7),
        kept in vec(any::<bool>(), 7),
        // why: shuffled, because the order routes were set in decides how many passes the aspects need.
        order in vec(any::<Index>(), 7),
        autos in vec(any::<bool>(), 7),
        since_left in option::of(-30_i32..=90),
        barriers in prop::sample::select(vec![
            BarrierState::Up,
            BarrierState::Lowering,
            BarrierState::Down,
            BarrierState::Raising,
        ]),
        failed in subsequence(SIGNALS.to_vec(), 0..=7),
        trains in vec(0_u32..17, 0..=2),
    ) {
        let sections = SIGNALS.map(|gx| (gx, gx + 2));
        let mut bench = with_routes(LINE, &sections, Preferred);
        let mut routes = join(&bench.state.routes, &joins);
        let mut keep = kept.iter();
        routes.retain(|_| *keep.next().unwrap());
        for (i, other) in (0..routes.len()).zip(&order) {
            routes.swap(i, other.index(kept.len()) % (i + 1));
        }
        for (route, auto) in routes.iter_mut().zip(autos) {
            route.kind = if auto { Auto } else { Preferred };
        }
        bench.state.routes = routes;
        bench.state.crossings[0].barriers = barriers;
        let time = bench.state.time;
        if let Some(since) = since_left {
            let first = time - f64::from(since);
            bench.state.departures.push(Departure {
                exit: bench.node(cell(16, 0)),
                clears_at: [first, first + 30.0, first + 60.0],
            });
        }
        for gx in failed {
            let node = bench.node(cell(gx, 0));
            bench.state.failures.push(Failure { node, failed_at: time, repair_at: time + 600.0 });
        }
        let is_occupied = |route: &Route, i: usize| trains.contains(&route.segs[i].node.0);
        prop_assert_eq!(
            compute_aspects(&bench.graph, &bench.state, is_occupied),
            reference_aspects(&bench.graph, &bench.state, is_occupied)
        );
    }
}

#[test]
fn stops_when_two_routes_never_agree_about_a_signal() {
    let mut bench = with_routes("X->->->->-X", &[(2, 4), (4, 6)], Preferred);
    let mut short = bench.state.routes[0].clone();
    short.segs.pop();
    bench.state.routes.push(short);
    assert_eq!(aspects(&bench, &[2]).len(), 1);
}
