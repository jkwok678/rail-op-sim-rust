//! Moving points by hand, and points that fail as they move.

use rail_core::timetable::Cell;
use rail_core::track::{Rail, TrackKind, opposite_link};

use super::{announced, is_diverging};
use crate::context::RunnerContext;
use crate::failures::{UsedKind, fails_now, has_failed, record_failure};
use crate::graph::{GraphNode, NodeId, RailGraph, RailIndex, node_at, place_name, step_from};
use crate::occupancy::{route_keys, train_keys};
use crate::route_lock::held_message;
use crate::types::{CommandResult, RunState, SimState};

/// why: rolled just before points move, so a refused click can never break them. The message, or `None` when they still work.
pub fn points_fail(ctx: &mut RunnerContext<'_>, id: NodeId, when: &str) -> Option<String> {
    if !fails_now(ctx, UsedKind::Points) {
        return None;
    }
    let message = format!("Points at {} failed {when}.", place_name(&ctx.graph[id]));
    record_failure(ctx, id, message.as_str());
    Some(message)
}

/// why: turned half round, one end of a crossover lands on the other.
fn is_half_turn_of(a: Rail, b: Rail) -> bool {
    [opposite_link(b.a), opposite_link(b.b)]
        .iter()
        .all(|&link| link == a.a || link == a.b)
}

/// why: the points whose diverging leg meets this one's. RailOS counts only a
/// true crossover, between two parallel straight tracks, so points that split
/// two ways, or two legs that merely meet, are not one.
fn other_end_of_crossover<'a>(graph: &'a RailGraph, node: &GraphNode) -> Option<&'a GraphNode> {
    let through = *node.rails.iter().find(|rail| !rail.secondary)?;
    let leg = *node.rails.iter().find(|rail| rail.secondary)?;
    if through.b != opposite_link(through.a) {
        return None;
    }
    let end = if leg.a == through.a || leg.a == through.b {
        leg.b
    } else {
        leg.a
    };
    let other = &graph[step_from(graph, node.id, end)?.node];
    let matches = other.kind == TrackKind::Switch
        && other
            .rails
            .iter()
            .all(|&rail| is_half_turn_of(if rail.secondary { leg } else { through }, rail));
    matches.then_some(other)
}

/// why: a click on one end of a crossover throws both, as in RailOS, unless
/// they already lie differently. Then it throws only the one clicked, which is
/// how the signaller brings them back together.
fn points_thrown_with<'a>(
    graph: &'a RailGraph,
    state: &SimState,
    node: &'a GraphNode,
) -> Vec<&'a GraphNode> {
    let diverging = |points: &GraphNode| is_diverging(points, state.lies[points.id]);
    let other =
        other_end_of_crossover(graph, node).filter(|other| diverging(other) == diverging(node));
    std::iter::once(node).chain(other).collect()
}

/// why: `clicked` is false for the other end of a crossover, so the refusal says which points are in the way.
fn held_points(
    graph: &RailGraph,
    state: &SimState,
    points: &GraphNode,
    clicked: bool,
) -> Option<String> {
    let [key, _] = points.occ_keys;
    if train_keys(graph, &state.trains).has(key) {
        let message = if clicked {
            "A train is on those points."
        } else {
            "A train is on the other end of that crossover."
        };
        return Some(message.to_owned());
    }
    let held = route_keys(graph, state).get(key)?;
    let otherwise = if clicked {
        "Those points are locked by a route."
    } else {
        "The other end of that crossover is locked by a route."
    };
    Some(held_message(state, Some(held), otherwise))
}

pub fn toggle_points(ctx: &mut RunnerContext<'_>, at: Cell) -> CommandResult {
    let graph = ctx.graph;
    let node = node_at(graph, at).map(|id| &graph[id]);
    let Some(node) = node.filter(|node| node.kind == TrackKind::Switch) else {
        return CommandResult::refused("Those are not points.");
    };
    let mut moving = points_thrown_with(graph, ctx.state, node);
    let mut problems = moving
        .iter()
        .filter_map(|points| held_points(graph, ctx.state, points, points.id == node.id));
    if let Some(problem) = problems.next() {
        return CommandResult::refused(problem);
    }
    if ctx.state.run == RunState::Paused {
        return CommandResult::refused("Points cannot be moved while paused.");
    }
    if has_failed(ctx.state, node.id) {
        return CommandResult::refused("Points failed, unable to change.");
    }
    moving.retain(|points| !has_failed(ctx.state, points.id));
    // why: both ends roll before either moves, as both may fail at once.
    let mut message = None;
    for points in &moving {
        let failure = points_fail(ctx, points.id, "during an attempt to change manually");
        message = message.or(failure);
    }
    if let Some(message) = message {
        return announced(message);
    }
    for points in moving {
        let lie = &mut ctx.state.lies[points.id];
        *lie = RailIndex(1 - lie.0);
    }
    CommandResult::done()
}
