use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use proptest::sample::{Index, subsequence};

use super::*;
use crate::context::testing::{Bench, train as make_train};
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

#[derive(Debug, Clone)]
enum AspectChange {
    Trains(Vec<Seg>),
    Routes(Vec<(bool, usize, usize)>),
    Kind(RouteKind),
    Barriers(BarrierState),
    Failures(Vec<i32>),
    Departure(Option<i32>),
    Time(i32),
    CutOne { at: usize, rear: bool },
}

fn apply_aspect_change(
    bench: &Bench,
    whole: &[Route],
    base_time: f64,
    state: &mut SimState,
    change: &AspectChange,
) {
    match change {
        AspectChange::Trains(segs) => {
            state.trains = segs
                .iter()
                .enumerate()
                .map(|(i, &seg)| {
                    let mut train = make_train(i as i64 + 1);
                    train.segs = vec![seg];
                    train
                })
                .collect();
        }
        AspectChange::Routes(cuts) => {
            // why: each route keeps its id and loses cells from its ends, as in play.
            state.routes = whole
                .iter()
                .zip(cuts)
                .filter_map(|(route, &(gone, cut, rear))| {
                    let end = route.segs.len().saturating_sub(cut);
                    if gone || rear >= end {
                        return None;
                    }
                    let mut route = route.clone();
                    route.segs = route.segs[rear..end].to_vec();
                    Some(route)
                })
                .collect();
        }
        AspectChange::Kind(kind) => {
            state.routes = whole
                .iter()
                .map(|route| {
                    let mut route = route.clone();
                    route.kind = *kind;
                    route
                })
                .collect();
        }
        AspectChange::Barriers(barriers) => {
            for crossing in &mut state.crossings {
                crossing.barriers = *barriers;
            }
        }
        AspectChange::Failures(gxs) => {
            state.failures = gxs
                .iter()
                .map(|&gx| Failure {
                    node: bench.node(cell(gx, 0)),
                    failed_at: 0.0,
                    repair_at: 1e9,
                })
                .collect();
        }
        AspectChange::Departure(since) => {
            let exit = bench.node(cell(16, 0));
            state.departures = since
                .map(|since| {
                    let first = base_time - f64::from(since);
                    Departure {
                        exit,
                        clears_at: [first, first + 30.0, first + 60.0],
                    }
                })
                .into_iter()
                .collect();
        }
        AspectChange::Time(later) => {
            state.time = base_time + f64::from(*later);
        }
        AspectChange::CutOne { at, rear } => {
            if let Some(route) = state.routes.get_mut(*at)
                && route.segs.len() > 1
            {
                if *rear {
                    route.segs.remove(0);
                } else {
                    route.segs.pop();
                }
            }
        }
    }
}

fn aspects_of(graph: &RailGraph, state: &SimState) -> PerNode<i32> {
    let occupied = train_keys(graph, &state.trains);
    reference_aspects(graph, state, |route, i| {
        route
            .segs
            .get(i)
            .is_some_and(|&seg| holder_of(graph, &occupied, seg).is_some())
    })
}

proptest! {
    #![proptest_config(cases(2000))]

    #[test]
    fn has_inputs_that_change_whenever_an_aspect_does(
        joins in vec(any::<bool>(), SIGNALS.len()),
        trains in vec(0_usize..14, 0..=2),
        cuts in vec((any::<bool>(), 0_usize..=2, 0_usize..=2), SIGNALS.len()),
        kind in prop_oneof![Just(Auto), Just(Preferred)],
        barriers in prop::sample::select(vec![
            BarrierState::Up,
            BarrierState::Lowering,
            BarrierState::Down,
            BarrierState::Raising,
        ]),
        failures in subsequence(SIGNALS.to_vec(), 0..=SIGNALS.len()),
        departure in option::of(-30_i32..=90),
        time in 0_i32..=120,
        change_idx in 0_usize..8,
        next_trains in vec(0_usize..14, 0..=2),
        next_cuts in vec((any::<bool>(), 0_usize..=2, 0_usize..=2), SIGNALS.len()),
        next_kind in prop_oneof![Just(Auto), Just(Preferred)],
        next_barriers in prop::sample::select(vec![
            BarrierState::Up,
            BarrierState::Lowering,
            BarrierState::Down,
            BarrierState::Raising,
        ]),
        next_failures in subsequence(SIGNALS.to_vec(), 0..=SIGNALS.len()),
        next_departure in option::of(-30_i32..=90),
        next_time in 0_i32..=120,
        cut_at in 0_usize..SIGNALS.len(),
        cut_rear in any::<bool>(),
    ) {
        let sections = SIGNALS.map(|gx| (gx, gx + 2));
        let bench = with_routes(LINE, &sections, Preferred);
        let whole = join(&bench.state.routes, &joins);
        let cells: Vec<Seg> = bench.state.routes.iter().flat_map(|r| r.segs.iter().copied()).collect();
        let base_time = bench.state.time;

        let mut before = bench.state.clone();
        for crossing in &mut before.crossings {
            crossing.barriers = BarrierState::Down;
        }
        let train_segs: Vec<Seg> = trains.into_iter().map(|i| cells[i % cells.len()]).collect();
        let route_cuts: Vec<(bool, usize, usize)> = cuts.into_iter().take(whole.len()).collect();
        apply_aspect_change(&bench, &whole, base_time, &mut before, &AspectChange::Routes(route_cuts));
        for route in &mut before.routes {
            route.kind = kind;
        }
        apply_aspect_change(&bench, &whole, base_time, &mut before, &AspectChange::Trains(train_segs));
        apply_aspect_change(&bench, &whole, base_time, &mut before, &AspectChange::Barriers(barriers));
        apply_aspect_change(&bench, &whole, base_time, &mut before, &AspectChange::Failures(failures));
        apply_aspect_change(&bench, &whole, base_time, &mut before, &AspectChange::Departure(departure));
        apply_aspect_change(&bench, &whole, base_time, &mut before, &AspectChange::Time(time));

        let mut cache = None;
        refresh_aspects_if_changed(&bench.graph, &mut before, &mut cache);
        prop_assert_eq!(&before.aspects, &aspects_of(&bench.graph, &before));

        let change = match change_idx {
            0 => AspectChange::Trains(next_trains.into_iter().map(|i| cells[i % cells.len()]).collect()),
            1 => AspectChange::Routes(next_cuts.into_iter().take(whole.len()).collect()),
            2 => AspectChange::Kind(next_kind),
            3 => AspectChange::Barriers(next_barriers),
            4 => AspectChange::Failures(next_failures),
            5 => AspectChange::Departure(next_departure),
            6 => AspectChange::Time(next_time),
            _ => AspectChange::CutOne { at: cut_at % whole.len(), rear: cut_rear },
        };
        let mut after = before.clone();
        apply_aspect_change(&bench, &whole, base_time, &mut after, &change);

        let unchanged = cache.as_ref().unwrap().matches(&after);
        refresh_aspects_if_changed(&bench.graph, &mut after, &mut cache);
        let fresh = aspects_of(&bench.graph, &after);
        prop_assert_eq!(&after.aspects, &fresh);
        if unchanged {
            prop_assert_eq!(&fresh, &aspects_of(&bench.graph, &before));
        }
    }
}

#[test]
fn tells_failed_track_from_a_train_that_has_just_left() {
    let sections = SIGNALS.map(|gx| (gx, gx + 2));
    let bench = with_routes(LINE, &sections, Preferred);
    let exit = bench.node(cell(16, 0));

    let mut failed = bench.state.clone();
    failed.failures = [exit, NodeId(0)]
        .into_iter()
        .map(|node| Failure {
            node,
            failed_at: 0.0,
            repair_at: 1e9,
        })
        .collect();

    let mut departing = bench.state.clone();
    departing.departures = vec![Departure {
        exit,
        clears_at: [1e9, 1e9, 1e9],
    }];

    assert!(!AspectInputs::of(&failed).matches(&departing));
}

#[test]
fn tells_automatic_from_preferred_when_a_train_has_just_left() {
    let mut bench = with_routes("X->-X", &[(2, 4)], Auto);
    let signal = bench.node(cell(2, 0));
    let exit = bench.node(cell(4, 0));
    for crossing in &mut bench.state.crossings {
        crossing.barriers = BarrierState::Down;
    }
    let start = bench.state.time;
    bench.state.departures.push(Departure {
        exit,
        clears_at: [start + 10.0, start + 20.0, start + 30.0],
    });

    let auto_state = bench.state.clone();
    let mut preferred_state = auto_state.clone();
    preferred_state.routes[0].kind = Preferred;
    assert!(!AspectInputs::of(&auto_state).matches(&preferred_state));

    let mut cache = None;
    let mut state = auto_state;
    refresh_aspects_if_changed(&bench.graph, &mut state, &mut cache);
    assert_eq!(state.aspects[signal], 0);

    state.routes[0].kind = Preferred;
    refresh_aspects_if_changed(&bench.graph, &mut state, &mut cache);
    assert_eq!(state.aspects[signal], 3);

    state.routes[0].kind = Auto;
    refresh_aspects_if_changed(&bench.graph, &mut state, &mut cache);
    assert_eq!(state.aspects[signal], 0);
}

#[test]
fn stops_when_two_routes_never_agree_about_a_signal() {
    let mut bench = with_routes("X->->->->-X", &[(2, 4), (4, 6)], Preferred);
    let mut short = bench.state.routes[0].clone();
    short.segs.pop();
    bench.state.routes.push(short);
    assert_eq!(aspects(&bench, &[2]).len(), 1);
}
