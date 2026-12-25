//! Signals: clear only when the way ahead is.

use rail_core::track::TrackKind;

use super::{failed_since, reference_aspects};
use crate::graph::{NodeId, RailGraph, is_facing_signal, occ_key_of};
use crate::occupancy::{Held, holder_of, train_keys};
use crate::types::{BarrierState, SimState, TrainId};

/// why: a failed signal is red whatever lies ahead. One that fails was red
/// already, or has a train running onto it, so it never drops in front of a
/// train too close to stop. That is why failures need no excuse in safe play.
pub(super) fn check_failed(
    graph: &RailGraph,
    prev: Option<&SimState>,
    state: &SimState,
    out: &mut Vec<String>,
) {
    let is_signal = |node: NodeId| graph[node].kind == TrackKind::Signal;
    for failure in &state.failures {
        let node = failure.node;
        if is_signal(node) && state.aspects[node] != 0 {
            out.push(format!("I14: failed signal {} is not red", node.0));
        }
    }
    let Some(prev) = prev else { return };
    for failure in failed_since(prev, state) {
        let node = failure.node;
        if !is_signal(node) || prev.aspects[node] == 0 {
            continue;
        }
        let mut under_trains = state.trains.iter().flat_map(|train| &train.segs);
        if !under_trains.any(|&seg| seg.node == node && is_facing_signal(graph, seg)) {
            out.push(format!("I14: signal {} failed while clear ahead", node.0));
        }
    }
}

pub(super) fn check_aspects(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    let occupied = train_keys(graph, &state.trains);
    let fresh = reference_aspects(graph, state, |route, i| {
        let seg = route.segs.get(i);
        seg.is_some_and(|&seg| holder_of(graph, &occupied, seg).is_some())
    });
    for node in &graph.nodes.0 {
        let (aspect, fresh) = (state.aspects[node.id], fresh[node.id]);
        let id = node.id.0;
        if aspect != fresh {
            out.push(format!(
                "I4: signal {id} shows {aspect}, recomputed {fresh}"
            ));
        }
        if aspect != 0 && !clear_ahead(graph, state, &occupied, node.id) {
            out.push(format!(
                "I4: signal {id} shows {aspect} with no clear route ahead of it"
            ));
        }
    }
}

/// why: worked out from the state alone, not with `reference_aspects`, so a bug
/// there that clears a signal into a train or an open crossing is still caught.
/// Only the section up to the next signal on the route must be clear; beyond
/// it, that signal's own red protects the train.
fn clear_ahead(
    graph: &RailGraph,
    state: &SimState,
    occupied: &Held<TrainId>,
    signal: NodeId,
) -> bool {
    state.routes.iter().any(|route| {
        let mut section = route
            .segs
            .iter()
            .skip_while(|seg| !(seg.node == signal && is_facing_signal(graph, **seg)));
        let Some(&first) = section.next() else {
            return false;
        };
        let beyond = section.take_while(|seg| !is_facing_signal(graph, **seg));
        std::iter::once(first).chain(beyond.copied()).all(|seg| {
            let open = graph[seg.node].crossing.is_none_or(|crossing| {
                let crossing = state.crossings.get(crossing);
                crossing.is_some_and(|c| c.barriers == BarrierState::Down)
            });
            open && !occupied.has(occ_key_of(graph, seg))
        })
    })
}
