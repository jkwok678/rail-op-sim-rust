//! Temporary speed restrictions, which fall on plain track by the minute.

use crate::context::RunnerContext;
use crate::disruptions::FailureKind;
use crate::failures::{failure_kind, has_failed, record_failure};
use crate::graph::{NodeId, RailGraph, place_name};
use crate::random::{random_below, random_item};

const DAY_MIN: f64 = 1440.0;

pub fn plain_track_of(graph: &RailGraph) -> Vec<NodeId> {
    let nodes = graph.nodes.0.iter();
    nodes
        .filter(|node| failure_kind(node) == Some(FailureKind::Track))
        .map(|node| node.id)
        .collect()
}

fn minute_of(time: f64) -> f64 {
    (time / 60.0).floor()
}

/// why: goes by the minute on the clock, not by 60 seconds since the last check,
/// so checks do not drift, and a jump of the clock gives one check, as in RailOS.
pub fn restrict_track(ctx: &mut RunnerContext<'_>) {
    let plain_track = ctx.plain_track;
    let state = &mut *ctx.state;
    let Some(days) = ctx.chances.track_days.at(state.failure_mode) else {
        return;
    };
    if plain_track.is_empty() || minute_of(state.time) <= minute_of(state.track_checked_at) {
        return;
    }
    state.track_checked_at = state.time;
    // why: at least 2, as in RailOS, or a huge railway would have one every minute.
    let one_in = f64::max(2.0, ((days * DAY_MIN) / plain_track.len() as f64).floor());
    if random_below(&mut state.random, one_in) != 0.0 {
        return;
    }
    let Some(&node) = random_item(&mut state.random, plain_track) else {
        return;
    };
    if has_failed(state, node) {
        return;
    }
    let message = format!(
        "Temporary Speed Restriction imposed at {}. Speed limit of 10km/hour applies until track repaired.",
        place_name(&ctx.graph[node])
    );
    record_failure(ctx, node, message);
}

#[cfg(test)]
mod tests;
