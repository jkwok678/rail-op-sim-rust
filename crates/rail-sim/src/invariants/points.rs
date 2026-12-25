//! Points: moved only when free, and lying the way each route needs.

use indexmap::IndexSet;
use rail_core::track::TrackKind;

use super::routes_of;
use crate::graph::{GraphNode, NodeId, RailGraph, RailIndex, Seg, step_from};
use crate::occupancy::{lies_against, train_keys};
use crate::types::{Route, SimState};

fn covers(route: &Route, node: NodeId) -> bool {
    route.segs.iter().any(|seg| seg.node == node)
}

/// why: a click throws the other end of a crossover too. Only that the two are joined is checked here.
fn meets_points(graph: &RailGraph, a: NodeId, b: NodeId) -> bool {
    (0..=8).any(|link| step_from(graph, a, link).is_some_and(|step| step.node == b))
}

fn uses_rail(node: &GraphNode, seg: &Seg, rail: RailIndex) -> bool {
    let mut paths = node.paths.iter();
    seg.node == node.id
        && paths.any(|p| p.entry == seg.entry && p.exit == seg.exit && p.rail == rail)
}

pub(super) fn check_switch_moves(
    graph: &RailGraph,
    prev: &SimState,
    state: &SimState,
    toggled: Option<NodeId>,
    out: &mut Vec<String>,
) {
    let occupied_before = train_keys(graph, &prev.trains);
    let set_before = |route: &Route| prev.routes.iter().any(|r| r.id == route.id);
    let switches = graph.nodes.0.iter().filter(|n| n.kind == TrackKind::Switch);
    for node in switches {
        let (before, after) = (prev.lies[node.id], state.lies[node.id]);
        if before == after {
            continue;
        }
        let where_ = format!(
            "switch {},{} ({}→{})",
            node.cell.gx, node.cell.gy, before.0, after.0
        );
        if node.occ_keys.iter().any(|&key| occupied_before.has(key)) {
            out.push(format!("I2: {where_} moved while a train was on it"));
        }
        if prev.routes.iter().any(|route| covers(route, node.id)) {
            out.push(format!("I2: {where_} moved while locked by a set route"));
        }
        // why: in prestart a route commits in the same command, so it was never pending.
        let committed_at_once = state.routes.iter().any(|route| {
            !set_before(route) && route.segs.iter().any(|seg| uses_rail(node, seg, after))
        });
        // why: a route that commits can be released or cancelled later in the same step, so only the pending lies are evidence.
        let pending_committed = prev.pending.as_ref().is_some_and(|before| {
            let still = state.pending.as_ref();
            still.is_none_or(|now| now.route.id != before.route.id)
                && before.lies.contains(&(node.id, after))
        });
        let toggled_free = toggled
            .is_some_and(|at| at == node.id || meets_points(graph, at, node.id))
            && !prev
                .pending
                .as_ref()
                .is_some_and(|pending| covers(&pending.route, node.id));
        if !committed_at_once && !pending_committed && !toggled_free {
            out.push(format!(
                "I2: {where_} moved with no route committing and no toggle"
            ));
        }
    }
}

/// why: read from both sides of the call, so points that fail in it must not move in it either.
pub(super) fn check_failed(
    graph: &RailGraph,
    prev: Option<&SimState>,
    state: &SimState,
    out: &mut Vec<String>,
) {
    if let Some(prev) = prev {
        let failures = prev.failures.iter().chain(&state.failures);
        let failed: IndexSet<NodeId> = failures.map(|f| f.node).collect();
        for node in failed {
            if prev.lies[node] != state.lies[node] {
                out.push(format!("I13: failed points {} moved", node.0));
            }
        }
    }
    for route in routes_of(state) {
        for &seg in &route.segs {
            let failed = state.failures.iter().any(|f| f.node == seg.node);
            if failed && lies_against(graph, &state.lies, seg) {
                out.push(format!(
                    "I13: route {} needs failed points {} the other way",
                    route.id, seg.node.0
                ));
            }
        }
    }
}

pub(super) fn check_routes_locked(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    for route in &state.routes {
        for &seg in &route.segs {
            if lies_against(graph, &state.lies, seg) {
                let cell = graph[seg.node].cell;
                out.push(format!(
                    "I2: route {} needs points {},{} the other way",
                    route.id, cell.gx, cell.gy
                ));
            }
        }
    }
}
