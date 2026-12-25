//! Trains: one to a rail, in one piece, and never past points set against them.

use indexmap::{IndexMap, IndexSet};

use crate::graph::{RailGraph, Seg, Step, occ_key_of, step_from};
use crate::occupancy::lies_against;
use crate::types::{RunStatus, SimState, Train, TrainId, TrainStatus};

/// why: built by hand, not with `train_keys`, which keeps only the last train on a shared key.
pub(super) fn check_occupancy(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    let mut by_key: IndexMap<u32, IndexSet<TrainId>> = IndexMap::new();
    for train in &state.trains {
        for &seg in &train.segs {
            let key = occ_key_of(graph, seg);
            by_key.entry(key).or_default().insert(train.id);
        }
    }
    let crashed = |id: &TrainId| state.trains[*id].status == TrainStatus::Crashed;
    for (key, ids) in by_key {
        if ids.len() < 2 || ids.iter().all(crashed) {
            continue;
        }
        let ids: Vec<String> = ids.iter().map(|id| id.0.to_string()).collect();
        let ids = ids.join(", ");
        out.push(format!("I1: trains {ids} share occupancy key {key}"));
    }
}

pub(super) fn check_shape(graph: &RailGraph, state: &SimState, out: &mut Vec<String>) {
    for train in &state.trains {
        let id = train.id.0;
        if train.segs.is_empty() {
            out.push(format!("I4: train {id} covers no segments"));
        }
        for (i, pair) in train.segs.windows(2).enumerate() {
            let &[a, b] = pair else { continue };
            let onto = Step {
                node: b.node,
                entry: b.entry,
            };
            if step_from(graph, a.node, a.exit) != Some(onto) {
                let j = i + 1;
                out.push(format!("I4: train {id} segments {i}→{j} do not join"));
            }
        }
    }
}

/// why: a train may stop on points set against it before it is through them, and turning round then makes that cell its rear.
fn turned_round_on(graph: &RailGraph, prev: &SimState, train: &Train, seg: Seg) -> bool {
    let Some(before) = prev.trains.find(train.id) else {
        return false;
    };
    let facing_back = Seg {
        entry: seg.exit,
        exit: seg.entry,
        ..seg
    };
    let turned = before.segs.last() == Some(&facing_back) || before.segs.first() == Some(&seg);
    turned && train.segs.first() == Some(&seg) && lies_against(graph, &prev.lies, seg)
}

/// why: points cannot move under a train, so any but its front cell lying against it means it ran through them and stayed on.
pub(super) fn check_derailed(
    graph: &RailGraph,
    prev: Option<&SimState>,
    state: &SimState,
    out: &mut Vec<String>,
) {
    for train in &state.trains {
        for &seg in train.segs.iter().rev().skip(1).rev() {
            if lies_against(graph, &state.lies, seg)
                && !prev.is_some_and(|prev| turned_round_on(graph, prev, train, seg))
            {
                let id = train.id.0;
                out.push(format!("I12: train {id} ran through points set against it"));
            }
        }
    }
}

pub(super) fn check_references(state: &SimState, out: &mut Vec<String>) {
    for node in &state.calling_on_signals {
        let mut holders = state.trains.iter().map(|t| t.allowed_call_on_node);
        if !holders.any(|holder| holder == Some(*node)) {
            let node = node.0;
            out.push(format!(
                "I4: signal node {node} shows calling-on for no train"
            ));
        }
    }
    for run in &state.runs {
        let Some(id) = run.train_id.filter(|_| run.status == RunStatus::Running) else {
            continue;
        };
        if state.trains.find(id).is_none() {
            out.push(format!(
                "I4: run {}#{} points at gone train {}",
                run.service, run.repeat, id.0
            ));
        }
    }
}
