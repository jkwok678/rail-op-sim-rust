//! The plainest working-out of the aspects, to hold `compute_aspects` to.
//!
//! why: full passes over every route, enough for the furthest one to settle,
//! looking at every train and crossing again each time. Too slow to run on each
//! step, but easy to trust. Change it only when the signalling rules change.

use crate::crossings::crossing_open;
use crate::graph::{NodeId, PerNode, RailGraph, ends_at_buffers, is_facing_signal, leaves_map};
use crate::routes::beyond_route;
use crate::types::{Route, RouteKind, SimState};

const RED: i32 = 0;
const GREEN: i32 = 3;

/// why: nothing to step up from. A train, a crossing that is not down, or the end of the route lies ahead.
const BLOCKED: i32 = -1;

/// why: one step less restrictive than the signal ahead, and red when that ahead is blocked.
fn behind(ahead: i32) -> i32 {
    if ahead < 0 { RED } else { GREEN.min(ahead + 1) }
}

/// why: a ground signal that is clear passes on its own aspect, so the one behind it does not step up.
fn past_signal(graph: &RailGraph, node: NodeId, aspect: i32) -> i32 {
    let ground = graph[node].signal_aspects == 1;
    if ground && aspect > 0 {
        aspect - 1
    } else {
        aspect
    }
}

fn end_value(graph: &RailGraph, state: &SimState, route: &Route, aspects: &PerNode<i32>) -> i32 {
    let Some(&last) = route.segs.last() else {
        return BLOCKED;
    };
    // why: the world beyond an exit is clear, unless a train has just left there
    // by automatic signals. Buffers count as a red signal.
    if leaves_map(graph, last) {
        let left = state.departures.iter().find(|d| d.exit == last.node);
        let Some(left) = left.filter(|_| route.kind == RouteKind::Auto) else {
            return GREEN;
        };
        let [yellow, double_yellow, green] = left.clears_at;
        return match state.time {
            time if time < yellow => BLOCKED,
            time if time < double_yellow => 0,
            time if time < green => 1,
            _ => GREEN,
        };
    }
    if ends_at_buffers(graph, last) {
        return RED;
    }
    match beyond_route(graph, state, route) {
        Some(next) if is_facing_signal(graph, next) => {
            past_signal(graph, next.node, aspects[next.node])
        }
        _ => BLOCKED,
    }
}

pub(crate) fn reference_aspects(
    graph: &RailGraph,
    state: &SimState,
    is_occupied: impl Fn(&Route, usize) -> bool,
) -> PerNode<i32> {
    let mut aspects = PerNode(vec![RED; graph.nodes.0.len()]);
    // why: the end of each route steps up at most three times, and every pass but the last moves at least one.
    for _ in 0..3 * state.routes.len() + 1 {
        for route in &state.routes {
            let mut ahead = end_value(graph, state, route, &aspects);
            for (i, &seg) in route.segs.iter().enumerate().rev() {
                if is_occupied(route, i) || !crossing_open(graph, state, seg.node) {
                    ahead = BLOCKED;
                }
                if is_facing_signal(graph, seg) {
                    let failed = state.failures.iter().any(|f| f.node == seg.node);
                    let aspect = if failed { RED } else { behind(ahead) };
                    aspects[seg.node] = aspect;
                    ahead = past_signal(graph, seg.node, aspect);
                }
            }
        }
    }
    aspects
}
