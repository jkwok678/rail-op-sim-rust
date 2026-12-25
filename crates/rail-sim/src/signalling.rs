//! What every signal shows.
//!
//! why: every aspect is recomputed each step. RailOS updates them incrementally;
//! recomputing is correct by construction and cheap on a hand-built railway.
//! A signal clears only along a set route, one step better than the next signal
//! ahead, and stays red while a train or a crossing that is not down stands between,
//! or until it is repaired if it has failed.

use std::ops::Range;

use rail_core::track::{SignalAspect, TrackKind};

use crate::crossings::crossing_open;
use crate::failures::has_failed;
use crate::graph::{
    NodeId, PerNode, RailGraph, Seg, ends_at_buffers, is_facing_signal, leaves_map, seg_length,
};
use crate::occupancy::{holder_of, train_keys};
use crate::routes::beyond_route;
use crate::types::{Departure, Route, RouteKind, SimState};

pub const RED: i32 = 0;
const GREEN: i32 = 3;

/// How many aspects there are, red to green.
const ASPECTS: usize = 4;

/// why: nothing to step up from. A train, a crossing that is not down, or the end of the route lies ahead.
const BLOCKED: i32 = -1;

/// why: one step less restrictive than the signal ahead, and red when that ahead is blocked.
fn behind(ahead: i32) -> i32 {
    if ahead < 0 { RED } else { GREEN.min(ahead + 1) }
}

/// why: a clear ground signal is not one a driver runs up to, so RailOS lets the
/// signal behind it show the same aspect, not one better. A red one counts as
/// any other red.
fn seen_from_behind(graph: &RailGraph, signal: NodeId, aspect: i32) -> i32 {
    let ground = graph[signal].signal_aspects == SignalAspect::Shunt.value();
    if ground && aspect > RED {
        aspect - 1
    } else {
        aspect
    }
}

/// why: signals beyond the railway are taken to stand this far apart, as in RailOS.
const OUTSIDE_SECTION_M: f64 = 1200.0;

/// why: however far back the last signal is, the train runs at least this far beyond the exit before it clears.
const MIN_CLEAR_M: f64 = 100.0;

const SLOW_MS: f64 = 20.0 / 3.6;

/// why: the same delay for each stage, because dividing by a crawl or a standstill would take for ever.
const SLOW_STAGE_S: f64 = 60.0;

/// why: metres from the exit back to and including the last signal, or the points before it.
fn last_section_m(graph: &RailGraph, segs: &[Seg]) -> f64 {
    let mut metres = 0.0;
    for &seg in segs.iter().rev() {
        if metres >= OUTSIDE_SECTION_M {
            break;
        }
        metres += seg_length(graph, seg);
        if is_facing_signal(graph, seg) || graph[seg.node].kind == TrackKind::Switch {
            break;
        }
    }
    metres
}

/// why: `speed` is in m/s, and the train is taken to keep to it. Only automatic
/// signals work themselves behind a train, so other routes record nothing.
pub fn record_departure(graph: &RailGraph, state: &mut SimState, seg: Seg, speed: f64) {
    let mut routes = state.routes.iter();
    let Some(route) =
        routes.find(|route| route.kind == RouteKind::Auto && route.segs.last() == Some(&seg))
    else {
        return;
    };
    let slow = speed <= SLOW_MS;
    let first_m = MIN_CLEAR_M.max(OUTSIDE_SECTION_M - last_section_m(graph, &route.segs));
    let first = state.time + if slow { SLOW_STAGE_S } else { first_m / speed };
    let stage = if slow {
        SLOW_STAGE_S
    } else {
        OUTSIDE_SECTION_M / speed
    };
    state.departures.retain(|d| d.exit != seg.node);
    state.departures.push(Departure {
        exit: seg.node,
        clears_at: [first, first + stage, first + 2.0 * stage],
    });
}

/// why: what the last signal steps up from, so blocked until the train is
/// clear of the first signal beyond the exit. Only automatic routes wait, as in
/// RailOS. A preferred or unrestricted route is the signaller's own decision.
fn beyond_exit(state: &SimState, route: &Route, exit: NodeId) -> i32 {
    let departure = state.departures.iter().find(|d| d.exit == exit);
    match departure {
        Some(departure) if route.kind == RouteKind::Auto => {
            let cleared = departure.clears_at.iter().filter(|&&at| state.time >= at);
            cleared.fold(BLOCKED, |stage, _| stage + 1)
        }
        _ => GREEN,
    }
}

struct RouteSignal {
    node: NodeId,
    /// why: something stands between this signal and the next one ahead on the route.
    blocked: bool,
    failed: bool,
}

/// What the last signal of a route steps up from.
enum RouteEnd {
    Value(i32),
    /// why: the signal past the end, whose own aspect may still be settling.
    Signal(NodeId),
}

/// why: the signals of every route are in one list, as this is worked out twice a step.
struct RouteAspects {
    /// why: far end first, the order the aspects step up in.
    signals: Range<usize>,
    end: RouteEnd,
}

fn route_end(graph: &RailGraph, state: &SimState, route: &Route) -> RouteEnd {
    let Some(&last) = route.segs.last() else {
        return RouteEnd::Value(BLOCKED);
    };
    if leaves_map(graph, last) {
        return RouteEnd::Value(beyond_exit(state, route, last.node));
    }
    // why: buffers count as a red signal.
    if ends_at_buffers(graph, last) {
        return RouteEnd::Value(RED);
    }
    match beyond_route(graph, state, route) {
        Some(next) if is_facing_signal(graph, next) => RouteEnd::Signal(next.node),
        _ => RouteEnd::Value(BLOCKED),
    }
}

/// why: trains and crossings do not move while aspects settle, so each route is walked once, not once a pass.
fn survey_route(
    graph: &RailGraph,
    state: &SimState,
    route: &Route,
    is_occupied: impl Fn(&Route, usize) -> bool,
    signals: &mut Vec<RouteSignal>,
) -> RouteAspects {
    let first = signals.len();
    let mut blocked = false;
    for (i, &seg) in route.segs.iter().enumerate().rev() {
        blocked = blocked || is_occupied(route, i) || !crossing_open(graph, state, seg.node);
        if !is_facing_signal(graph, seg) {
            continue;
        }
        signals.push(RouteSignal {
            node: seg.node,
            blocked,
            failed: has_failed(state, seg.node),
        });
        blocked = false;
    }
    RouteAspects {
        signals: first..signals.len(),
        end: route_end(graph, state, route),
    }
}

/// why: true when an aspect moved, so a pass that moves none is the last one needed.
fn step_up(
    graph: &RailGraph,
    end: &RouteEnd,
    signals: &[RouteSignal],
    aspects: &mut PerNode<i32>,
) -> bool {
    let mut ahead = match *end {
        RouteEnd::Value(value) => value,
        RouteEnd::Signal(signal) => seen_from_behind(graph, signal, aspects[signal]),
    };
    let mut moved = false;
    for signal in signals {
        let aspect = if signal.failed {
            RED
        } else {
            behind(if signal.blocked { BLOCKED } else { ahead })
        };
        ahead = seen_from_behind(graph, signal.node, aspect);
        let shown = &mut aspects[signal.node];
        moved |= *shown != aspect;
        *shown = aspect;
    }
    moved
}

/// Works every signal out again from where the trains are.
pub fn refresh_aspects(graph: &RailGraph, state: &mut SimState) {
    let occupied = train_keys(graph, &state.trains);
    state.aspects = compute_aspects(graph, state, |route, i| {
        let seg = route.segs.get(i);
        seg.is_some_and(|&seg| holder_of(graph, &occupied, seg).is_some())
    });
}

/// `is_occupied` says whether a train is in the way at one place along a route.
pub fn compute_aspects(
    graph: &RailGraph,
    state: &SimState,
    is_occupied: impl Fn(&Route, usize) -> bool,
) -> PerNode<i32> {
    let mut aspects = PerNode(vec![RED; graph.nodes.0.len()]);
    let mut signals = Vec::new();
    let routes: Vec<RouteAspects> = state
        .routes
        .iter()
        .map(|route| survey_route(graph, state, route, &is_occupied, &mut signals))
        .collect();
    // why: every pass starts from red and only steps up, so this ends. Ground signals make the number of passes depend on the railway.
    // why: a damaged session can have two routes that disagree about a signal for ever. More passes than signals times aspects can only mean that.
    let most_passes = signals.len().saturating_mul(ASPECTS).saturating_add(1);
    for _ in 0..most_passes {
        let mut moved = false;
        for route in &routes {
            let signals = signals.get(route.signals.clone()).unwrap_or_default();
            moved |= step_up(graph, &route.end, signals, &mut aspects);
        }
        if !moved {
            break;
        }
    }
    aspects
}

#[cfg(test)]
mod tests;
