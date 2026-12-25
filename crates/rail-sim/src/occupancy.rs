//! Which rails and crossed diagonals are held, and following the track over the points.

use crate::graph::{
    GraphPath, NodeId, PerNode, RailGraph, RailIndex, Seg, Step, crossing_diagonal,
    diagonal_keys_of, occ_key_of, path_of, step_from,
};
use crate::types::{Route, SimState, Train, TrainId};
use rail_core::track::TrackKind;

/// Who holds each occupation key.
///
/// why: made afresh several times a step, and keys are small whole numbers, so a
/// list by key is quicker than hashing them.
#[derive(Debug, Clone, PartialEq)]
pub struct Held<T>(Vec<Option<T>>);

impl<T> Default for Held<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: Copy> Held<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has(&self, key: u32) -> bool {
        self.get(key).is_some()
    }

    pub fn get(&self, key: u32) -> Option<T> {
        self.0.get(key as usize).copied().flatten()
    }

    pub fn set(&mut self, key: u32, holder: T) {
        let at = key as usize;
        if at >= self.0.len() {
            self.0.resize(at + 1, None);
        }
        if let Some(place) = self.0.get_mut(at) {
            *place = Some(holder);
        }
    }
}

/// why: a segment holds its rail and any crossed diagonal it touches.
pub fn hold<T: Copy>(graph: &RailGraph, held: &mut Held<T>, seg: Seg, holder: T) {
    held.set(occ_key_of(graph, seg), holder);
    for key in diagonal_keys_of(graph, seg) {
        held.set(key, holder);
    }
}

/// why: what one route or train holds, by the segment that holds it.
pub fn held_by(graph: &RailGraph, segs: &[Seg]) -> Held<Seg> {
    let mut held = Held::new();
    for &seg in segs {
        hold(graph, &mut held, seg, seg);
    }
    held
}

/// why: keyed by `occ_keys`, so a flyover's two rails are separate and every
/// other cell is one key however many rails it has. Crossed diagonals are held
/// as well as cells, so look a segment up with `holder_of`.
pub fn train_keys<'a>(
    graph: &RailGraph,
    trains: impl IntoIterator<Item = &'a Train>,
) -> Held<TrainId> {
    let mut keys = Held::new();
    for train in trains {
        for &seg in &train.segs {
            hold(graph, &mut keys, seg, train.id);
        }
    }
    keys
}

/// why: a route that is still being set, or locked, already holds its rails, so another route cannot take them.
pub fn route_keys<'a>(graph: &RailGraph, state: &'a SimState) -> Held<&'a Route> {
    let pending = state.pending.iter().map(|pending| &pending.route);
    let locked = state.locked_routes.iter().map(|lock| &lock.route);
    hold_routes(graph, state.routes.iter().chain(pending).chain(locked))
}

pub(crate) fn hold_routes<'a>(
    graph: &RailGraph,
    routes: impl Iterator<Item = &'a Route>,
) -> Held<&'a Route> {
    let mut keys = Held::new();
    for route in routes {
        for &seg in &route.segs {
            hold(graph, &mut keys, seg, route);
        }
    }
    keys
}

/// why: the held key of a diagonal that crosses this segment. A diagonal never
/// fouls itself, so one train may follow another over the corner.
pub fn fouled_key<T: Copy>(graph: &RailGraph, held: &Held<T>, seg: Seg) -> Option<u32> {
    diagonal_keys_of(graph, seg)
        .map(crossing_diagonal)
        .find(|&crossing| held.has(crossing))
}

/// why: what stops this segment being used, whether it is on the same rail or on a diagonal that crosses it.
pub fn holder_of<T: Copy>(graph: &RailGraph, held: &Held<T>, seg: Seg) -> Option<T> {
    held.get(occ_key_of(graph, seg))
        .or_else(|| held.get(fouled_key(graph, held, seg)?))
}

pub fn same_seg(a: Seg, b: Seg) -> bool {
    a == b
}

/// why: the lie is ignored here. The caller picks a path once it knows which way the points are thrown.
pub fn paths_from(
    graph: &RailGraph,
    node: NodeId,
    entry: u8,
) -> impl Iterator<Item = &GraphPath> + Clone {
    let paths = graph[node].paths.iter();
    paths.filter(move |path| path.entry == entry)
}

/// why: facing a switch follows the lie. Trailing one takes the only way out,
/// even when the switch lies the other way.
pub fn follow_seg(graph: &RailGraph, lies: &PerNode<RailIndex>, step: Step) -> Option<Seg> {
    let mut options = paths_from(graph, step.node, step.entry);
    let first = options.clone().next()?;
    let chosen = options
        .find(|path| path.rail == lies[step.node])
        .unwrap_or(first);
    Some(Seg {
        node: step.node,
        entry: chosen.entry,
        exit: chosen.exit,
    })
}

pub fn lies_against(graph: &RailGraph, lies: &PerNode<RailIndex>, seg: Seg) -> bool {
    graph[seg.node].kind == TrackKind::Switch
        && path_of(graph, seg).is_some_and(|path| path.rail != lies[seg.node])
}

pub fn next_seg(graph: &RailGraph, lies: &PerNode<RailIndex>, seg: Seg) -> Option<Seg> {
    follow_seg(graph, lies, step_from(graph, seg.node, seg.exit)?)
}

#[cfg(test)]
mod tests;
