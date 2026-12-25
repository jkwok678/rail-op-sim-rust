//! The search for the cheapest way from one place to another.

use std::iter::successors;

use indexmap::{IndexMap, IndexSet};
use rail_core::min_heap::MinHeap;
use rail_core::track::TrackKind;

use super::{follows_preferred, is_diverging, is_junction, prefers};
use crate::graph::{
    LINKS_PER_NODE, NodeId, PerNode, RailGraph, RailIndex, Seg, ends_at_buffers, is_facing_signal,
    leaves_map, occ_key_of, path_of, step_from,
};
use crate::occupancy::paths_from;
use crate::types::RouteKind;

/// why: a loop must not search forever. Past this many segments the route is refused.
pub const SEARCH_LIMIT: usize = 20_000;

/// why: the route must pass every via point, in order, before it may reach the end.
pub struct Goal {
    pub end: NodeId,
    pub vias: Vec<NodeId>,
}

/// why: compared in this order, so the shortest route wins, then the
/// straightest, then the one that moves fewest points. The order keeps the
/// search deterministic.
#[derive(Clone, Copy)]
struct Cost {
    length_m: f64,
    diverging: u32,
    moves: u32,
}

impl Cost {
    fn of(graph: &RailGraph, lies: &PerNode<RailIndex>, seg: Seg) -> Self {
        let node = &graph[seg.node];
        let path = path_of(graph, seg);
        // why: a cell with no length set still costs a metre, so a zero-length cell is not free to run over.
        let length_m = path.map_or(0.0, |path| path.length_m).max(1.0);
        let rail = path.map(|path| path.rail);
        let Some(rail) = rail.filter(|rail| node.kind == TrackKind::Switch && rail.0 >= 0) else {
            return Self {
                length_m,
                diverging: 0,
                moves: 0,
            };
        };
        Self {
            length_m,
            diverging: u32::from(is_diverging(node, rail)),
            moves: u32::from(lies[seg.node] != rail),
        }
    }

    fn cheaper_than(self, other: Self) -> bool {
        if self.length_m != other.length_m {
            self.length_m < other.length_m
        } else if self.diverging != other.diverging {
            self.diverging < other.diverging
        } else {
            self.moves < other.moves
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            length_m: self.length_m + other.length_m,
            diverging: self.diverging + other.diverging,
            moves: self.moves + other.moves,
        }
    }
}

#[derive(Clone, Copy)]
struct SearchNode {
    seg: Seg,
    /// Its place in `Frontier::reached`.
    parent: Option<usize>,
    /// why: how many via points the route has passed, so it must reach them in order.
    leg: usize,
}

#[derive(Clone, Copy)]
struct Candidate {
    node: SearchNode,
    /// Its place in `Frontier::reached`.
    at: usize,
    cost: Cost,
    done: bool,
}

/// What the search has reached and has still to look at.
struct Frontier {
    legs: usize,
    reached: Vec<SearchNode>,
    queue: MinHeap<Candidate, fn(&Candidate, &Candidate) -> bool>,
    best: IndexMap<usize, Cost>,
    settled: IndexSet<usize>,
}

impl Frontier {
    fn new(goal: &Goal) -> Self {
        Self {
            legs: goal.vias.len() + 1,
            reached: Vec::new(),
            queue: MinHeap::new(|a, b| a.cost.cheaper_than(b.cost)),
            best: IndexMap::new(),
            settled: IndexSet::new(),
        }
    }

    /// why: the exit is part of the key. Facing points have two legs from one node and entry. The leg is too, so a route may pass a cell again only on a later leg.
    fn key(&self, SearchNode { seg, leg, .. }: SearchNode) -> usize {
        let way = (seg.node.index() * LINKS_PER_NODE + usize::from(seg.entry)) * LINKS_PER_NODE
            + usize::from(seg.exit);
        way * self.legs + leg
    }

    fn add(&mut self, node: SearchNode, cost: Cost, done: bool) {
        let at = self.reached.len();
        self.reached.push(node);
        self.queue.push(Candidate {
            node,
            at,
            cost,
            done,
        });
    }

    fn offer(&mut self, node: SearchNode, cost: Cost) {
        let key = self.key(node);
        let known = self.best.get(&key);
        if self.settled.contains(&key) || known.is_some_and(|&known| !cost.cheaper_than(known)) {
            return;
        }
        self.best.insert(key, cost);
        self.add(node, cost, false);
    }

    /// From one node back to the start.
    fn back_from(&self, node: SearchNode) -> impl Iterator<Item = Seg> {
        successors(Some(node), |node| self.reached.get(node.parent?).copied()).map(|node| node.seg)
    }

    fn unwind(&self, node: SearchNode) -> Vec<Seg> {
        let mut segs: Vec<Seg> = self.back_from(node).collect();
        segs.reverse();
        segs
    }
}

enum Arrival {
    Include,
    Before,
}

pub struct Search<'a> {
    pub graph: &'a RailGraph,
    pub lies: &'a PerNode<RailIndex>,
    pub kind: RouteKind,
    pub starts: Vec<Seg>,
    pub goal: Goal,
}

impl Search<'_> {
    /// why: a route counts as found only when it is the cheapest left, so a longer
    /// one that arrives first does not win. `over_crossings` asks whether crossings
    /// are all that stop an automatic route.
    pub fn run(&self, free: impl Fn(Seg) -> bool, over_crossings: bool) -> Option<Vec<Seg>> {
        let mut frontier = Frontier::new(&self.goal);
        for &seg in &self.starts {
            let start = SearchNode {
                seg,
                parent: None,
                leg: 0,
            };
            frontier.offer(start, Cost::of(self.graph, self.lies, seg));
        }
        for _ in 0..SEARCH_LIMIT {
            let next = frontier.queue.pop()?;
            if next.done {
                return Some(frontier.unwind(next.node));
            }
            if frontier.settled.insert(frontier.key(next.node)) {
                self.expand(&mut frontier, next, &free, over_crossings);
            }
        }
        None
    }

    fn expand(
        &self,
        frontier: &mut Frontier,
        current: Candidate,
        free: impl Fn(Seg) -> bool,
        over_crossings: bool,
    ) {
        let from = current.node.seg;
        let Some(step) = step_from(self.graph, from.node, from.exit) else {
            return;
        };
        for path in paths_from(self.graph, step.node, step.entry) {
            let seg = Seg {
                node: step.node,
                entry: path.entry,
                exit: path.exit,
            };
            let Some(leg) = self.leg_after(frontier, current.node, seg) else {
                continue;
            };
            let arrival = self.arrival(seg);
            if matches!(arrival, Some(Arrival::Before)) {
                frontier.add(current.node, current.cost, true);
                continue;
            }
            let cost = current.cost.plus(Cost::of(self.graph, self.lies, seg));
            let node = SearchNode {
                seg,
                parent: Some(current.at),
                leg,
            };
            if arrival.is_some() {
                if free(seg) {
                    frontier.add(node, cost, true);
                }
            } else if self.can_extend(seg, over_crossings) && free(seg) {
                frontier.offer(node, cost);
            }
        }
    }

    fn arrival(&self, seg: Seg) -> Option<Arrival> {
        let Self { graph, kind, .. } = *self;
        if seg.node != self.goal.end {
            return None;
        }
        if is_facing_signal(graph, seg) {
            return Some(Arrival::Before);
        }
        let include = if !follows_preferred(kind) {
            !is_junction(&graph[seg.node])
        } else {
            leaves_map(graph, seg) || (ends_at_buffers(graph, seg) && kind != RouteKind::Auto)
        };
        include.then_some(Arrival::Include)
    }

    /// why: `None` when the step may not be taken: it reaches the end before every
    /// via point is passed, or runs over a rail the route already holds.
    fn leg_after(&self, frontier: &Frontier, from: SearchNode, seg: Seg) -> Option<usize> {
        let Goal { end, vias } = &self.goal;
        if vias.is_empty() {
            return Some(0);
        }
        let passes = vias.get(from.leg) == Some(&seg.node);
        let passed = from.leg + usize::from(passes);
        if passed < vias.len() && seg.node == *end {
            return None;
        }
        // why: legs between via points may cross, but one route cannot lock the same rail twice.
        let key = occ_key_of(self.graph, seg);
        let runs_over = frontier
            .back_from(from)
            .any(|held| occ_key_of(self.graph, held) == key);
        (!runs_over).then_some(passed)
    }

    fn can_extend(&self, seg: Seg, over_crossings: bool) -> bool {
        if !follows_preferred(self.kind) {
            return true;
        }
        let node = &self.graph[seg.node];
        if self.kind == RouteKind::Auto && node.crossing.is_some() && !over_crossings {
            return false;
        }
        prefers(node, seg.entry, seg.exit)
    }
}
