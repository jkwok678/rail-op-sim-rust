//! A session saved part way through.

use serde::{Deserialize, Deserializer, Serialize};

use crate::failures::failure_kind;
use crate::graph::{NodeId, RailGraph, Seg};
use crate::types::{LogLine, MaxLateness, SimState, TrainControl};

/// why: a session saved mid-run must come back exactly, so the snapshot is the
/// engine's own state plus the log already shown. It is checked on the way in,
/// because it is read back from storage that another build may have written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSnapshot {
    pub state: SimState,
    pub log: Vec<LogLine>,
    /// why: the log is cut, so the greatest lateness of the lines left out is kept here.
    pub max_lateness: MaxLateness,
    /// why: true once lines have been cut from the front of the log, so a file made from it can say the start is missing.
    pub log_cut: bool,
}

/// why: matches the operate panel's own limit, so a long session does not grow every save.
pub const SNAPSHOT_LOG_LIMIT: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidSnapshotError {
    #[error("The saved session is not usable. {0}")]
    NotUsable(String),
    #[error("The saved session belongs to a different railway.")]
    DifferentRailway,
}

/// Reads a snapshot from any format, such as a `serde_json::Value`.
pub fn parse_engine_snapshot<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<EngineSnapshot, InvalidSnapshotError> {
    serde_path_to_error::deserialize(input)
        .map_err(|error| InvalidSnapshotError::NotUsable(error.to_string()))
}

/// why: node ids are positions in the graph built from the railway, so a
/// snapshot taken on another railway would point at the wrong track. This is
/// the cheap structural check; a node id past the end is refused too.
pub fn check_snapshot_fits(
    graph: &RailGraph,
    snapshot: &EngineSnapshot,
) -> Result<(), InvalidSnapshotError> {
    let state = &snapshot.state;
    let nodes = graph.nodes.0.len();
    let fits = state.lies.0.len() == nodes
        && state.aspects.0.len() == nodes
        && state.crossings.len() == graph.crossings.len()
        && segs_of(state).all(|s| s.node.index() < nodes)
        && state.departures.iter().all(|d| d.exit.index() < nodes)
        && state.failures.iter().all(|failure| {
            let node = graph.nodes.0.get(failure.node.index());
            node.and_then(failure_kind).is_some()
        })
        && nodes_of(state).all(|node| node.index() < nodes);
    if fits {
        Ok(())
    } else {
        Err(InvalidSnapshotError::DifferentRailway)
    }
}

/// The nodes named on their own, not as part of a segment.
fn nodes_of(state: &SimState) -> impl Iterator<Item = NodeId> {
    let pending = state.pending.iter().flat_map(|pending| &pending.lies);
    let allowed = state.trains.iter().flat_map(|train| {
        let red = match &train.control {
            TrainControl::Signaller {
                allowed_red_signal_node,
                ..
            } => *allowed_red_signal_node,
            TrainControl::Timetable => None,
        };
        [train.allowed_call_on_node, red]
    });
    let signals = state.calling_on_signals.iter().copied();
    signals
        .chain(pending.map(|&(node, _)| node))
        .chain(allowed.flatten())
}

fn segs_of(state: &SimState) -> impl Iterator<Item = &Seg> {
    let routes = state.routes.iter();
    let pending = state.pending.iter().map(|pending| &pending.route);
    let locked = state.locked_routes.iter().map(|locked| &locked.route);
    routes
        .chain(pending)
        .chain(locked)
        .flat_map(|route| &route.segs)
        .chain(state.trains.iter().flat_map(|train| &train.segs))
}

/// why: a copy, so the saved snapshot cannot change under the engine that was built from it.
pub fn take_snapshot(
    state: &SimState,
    log: &[LogLine],
    max_lateness: &MaxLateness,
    log_cut_before: bool,
) -> EngineSnapshot {
    let cut = log.len().saturating_sub(SNAPSHOT_LOG_LIMIT);
    EngineSnapshot {
        state: state.clone(),
        log: log.iter().skip(cut).cloned().collect(),
        max_lateness: max_lateness.clone(),
        log_cut: log_cut_before || cut > 0,
    }
}

#[cfg(test)]
mod tests;
