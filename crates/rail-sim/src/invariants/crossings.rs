//! Level crossings: barriers that rise only when nothing is over them.

use super::InvariantOptions;
use crate::graph::RailGraph;
use crate::occupancy::{hold_routes, train_keys};
use crate::types::{BarrierState, SimState};

/// why: a barrier that starts to rise must have had no train or route over it.
/// A step looks at the state it began from. A command, such as a cancel before
/// the clock starts, looks at the state it left. Locks are read after either,
/// because a step lets go of the ones whose time is up before it works barriers.
pub(super) fn check_rises(
    graph: &RailGraph,
    prev: &SimState,
    state: &SimState,
    options: InvariantOptions,
    out: &mut Vec<String>,
) {
    if graph.crossings.is_empty() {
        return;
    }
    let evidence = if options.after_command { state } else { prev };
    let trains = train_keys(graph, &evidence.trains);
    let held = super::routes_of(evidence).chain(super::locked_routes_of(state));
    let routes = hold_routes(graph, held);
    let states = prev.crossings.iter().zip(&state.crossings);
    for (i, (crossing, (before, after))) in graph.crossings.iter().zip(states).enumerate() {
        let gx = crossing.nodes.first().map_or(0, |&id| graph[id].cell.gx);
        let where_ = format!("crossing {i} at {gx}");
        if after.manual && after.barriers == BarrierState::Up {
            out.push(format!(
                "I7: {where_} is up but still marked as lowered by hand"
            ));
        }
        if before.manual && !after.manual && after.barriers != BarrierState::Up {
            out.push(format!(
                "I7: {where_} lost its hand-lowered mark before it was up"
            ));
        }
        let rising = before.barriers == BarrierState::Down
            && matches!(after.barriers, BarrierState::Raising | BarrierState::Up);
        if !rising {
            continue;
        }
        if before.manual && options.toggled_crossing != Some(i) {
            out.push(format!(
                "I7: {where_} was lowered by hand and rose by itself"
            ));
        }
        let mut keys = crossing.nodes.iter().flat_map(|&id| graph[id].occ_keys);
        if keys.clone().any(|key| trains.has(key)) {
            out.push(format!("I7: {where_} began to rise under a train"));
        }
        if keys.any(|key| routes.has(key)) {
            out.push(format!("I7: {where_} began to rise under a route"));
        }
    }
}
