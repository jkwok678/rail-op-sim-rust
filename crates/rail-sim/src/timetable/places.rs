//! Where a train stands, and turning it round.

use rail_core::numbers;

use crate::context::RunnerContext;
use crate::graph::{RailGraph, Seg, place_name, seg_length};
use crate::routes::release_on_reversal;
use crate::trains::{TRAIN_CELLS, cells_into};
use crate::types::{Train, TrainId};

pub(super) const fn flip(seg: Seg) -> Seg {
    Seg {
        node: seg.node,
        entry: seg.exit,
        exit: seg.entry,
    }
}

pub(super) fn named(name: Option<&String>) -> Option<&str> {
    name.map(String::as_str).filter(|name| !name.is_empty())
}

pub(super) fn standing_at(graph: &RailGraph, train: &Train) -> String {
    if let Some(at) = named(train.working.at.as_ref()) {
        return at.to_owned();
    }
    match train.segs.last() {
        Some(seg) => place_name(&graph[seg.node]),
        None => "the railway".to_owned(),
    }
}

/// why: the old rear becomes the front, so the train leaves back the way it came without changing cells.
pub fn reverse(ctx: &mut RunnerContext<'_>, train: TrainId) {
    let graph = ctx.graph;
    let segs = &ctx.state.trains[train].segs;
    let (Some(&rear), Some(&lead)) = (segs.first(), segs.last()) else {
        return;
    };
    release_on_reversal(graph, ctx.state, train);
    let train = &mut ctx.state.trains[train];
    let behind = cells_into(graph, lead, train.front_m) + train.segs.len() as f64 - 1.0;
    let rear_into = numbers::max(0.0, behind - TRAIN_CELLS);
    train.segs = train.segs.iter().rev().map(|&seg| flip(seg)).collect();
    train.front_m = (1.0 - rear_into) * seg_length(graph, rear);
}
