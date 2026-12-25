//! What must hold of the interlocking after every command and step.

mod crossings;
mod points;
mod reference_aspects;
mod routes;
mod signals;
mod trains;

pub(crate) use reference_aspects::reference_aspects;

use crate::engine::Engine;
use crate::graph::{NodeId, RailGraph, node_at};
use crate::types::{Failure, Route, SimCommand, SimState};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct InvariantOptions {
    /// why: the safe property forbids any SPAD or crash; the any-operation one lets the signaller cause them.
    pub safe: bool,
    /// why: a lie change is only legitimate from `TogglePoints` on that node, or from a route committing.
    pub toggled_node: Option<NodeId>,
    /// why: the index of the crossing a `ToggleCrossing` named, the only thing that may start a hand-lowered one rising.
    pub toggled_crossing: Option<usize>,
    /// why: a command can cancel a route and let barriers rise in the same call, so only the state after it shows what was over them.
    pub after_command: bool,
}

impl InvariantOptions {
    /// What a command may do to the points and the crossings.
    pub fn after(graph: &RailGraph, command: &SimCommand) -> Self {
        let mut options = Self {
            after_command: true,
            ..Self::default()
        };
        match *command {
            SimCommand::TogglePoints { at } => options.toggled_node = node_at(graph, at),
            SimCommand::ToggleCrossing { at } => {
                options.toggled_crossing = node_at(graph, at).and_then(|id| graph[id].crossing);
            }
            _ => {}
        }
        options
    }
}

/// why: every violation is listed, so one failing case shows every invariant it broke.
pub(crate) fn check_invariants(
    engine: &Engine,
    prev: Option<&SimState>,
    options: InvariantOptions,
) -> Vec<String> {
    let (graph, state) = (engine.graph(), engine.state());
    let mut out = Vec::new();
    trains::check_occupancy(graph, state, &mut out);
    if let Some(prev) = prev {
        points::check_switch_moves(graph, prev, state, options.toggled_node, &mut out);
        crossings::check_rises(graph, prev, state, options, &mut out);
    }
    points::check_failed(graph, prev, state, &mut out);
    signals::check_failed(graph, prev, state, &mut out);
    points::check_routes_locked(graph, state, &mut out);
    routes::check_conflicts(graph, state, &mut out);
    routes::check_locks(graph, prev, state, &mut out);
    routes::check_corners(graph, state, &mut out);
    trains::check_shape(graph, state, &mut out);
    trains::check_derailed(graph, prev, state, &mut out);
    routes::check_none_under_train(graph, state, &mut out);
    routes::check_joined(graph, state, &mut out);
    routes::check_ends(graph, state, &mut out);
    trains::check_references(state, &mut out);
    routes::check_departures(graph, state, &mut out);
    signals::check_aspects(graph, state, &mut out);
    let counters = &state.counters;
    let (spads, crashed, derailments) = (
        counters.spads,
        counters.crashed_trains,
        counters.derailments,
    );
    if options.safe && spads + crashed + derailments > 0.0 {
        out.push(format!(
            "safe: {spads} SPADs, {crashed} crashed trains and {derailments} derailments"
        ));
    }
    out
}

/// Every route that is set or being set.
fn routes_of(state: &SimState) -> impl Iterator<Item = &Route> {
    let pending = state.pending.iter().map(|pending| &pending.route);
    state.routes.iter().chain(pending)
}

fn locked_routes_of(state: &SimState) -> impl Iterator<Item = &Route> {
    state.locked_routes.iter().map(|lock| &lock.route)
}

pub(crate) fn failed_since<'a>(
    prev: &'a SimState,
    state: &'a SimState,
) -> impl Iterator<Item = &'a Failure> {
    let failed_before = |failure: &Failure| prev.failures.iter().any(|p| p.node == failure.node);
    state.failures.iter().filter(move |f| !failed_before(f))
}

#[cfg(test)]
mod tests;
