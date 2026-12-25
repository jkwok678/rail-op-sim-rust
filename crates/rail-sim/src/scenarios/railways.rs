//! The hand-built railways that random play runs on, and the cells worth naming on each.

use std::fmt;

use rail_core::map::RailMap;
use rail_core::timetable::Cell;
use rail_core::track::{TrackKind, opposite_link};

use crate::fixtures::{
    crossed_diagonals, crossing_lines, crossover_points, line, linked_line, passing_loop,
    signalled_loop,
};
use crate::graph::{NodeId, PerNode, RailGraph, RailIndex, Seg, build_graph, diagonal_keys_of};
use crate::graph::{is_facing_signal, step_from};
use crate::occupancy::{lies_against, next_seg};
use crate::trains::start_position;

#[derive(Clone, Copy)]
pub(super) struct Railway {
    pub name: &'static str,
    pub make: fn() -> RailMap,
}

impl fmt::Debug for Railway {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

const fn railway(name: &'static str, make: fn() -> RailMap) -> Railway {
    Railway { name, make }
}

pub(super) const SIGNALS_IN_A_ROW: Railway = railway("signals in a row", || line("X>->->-<-<-<-X"));
const SIGNALS_SIDE_BY_SIDE: Railway = railway("signals side by side", || line("X>>->-<<->-<>-X"));
const GROUND_SIGNALS: Railway = railway("ground signals", || line("X>-s->s-s->-X"));
const PASSING_LOOP: Railway = railway("passing loop", passing_loop);
pub(super) const SIGNALLED_LOOP: Railway = railway("signalled loop", || signalled_loop(true));
pub(super) const LINKED_LINE: Railway = railway("linked line", || linked_line(true));
const CROSSOVER_POINTS: Railway = railway("crossover points", crossover_points);

pub(super) const ALL: [Railway; 13] = [
    railway("two-way line", || line("X->-P-<-X")),
    SIGNALS_IN_A_ROW,
    SIGNALS_SIDE_BY_SIDE,
    GROUND_SIGNALS,
    railway("level crossing", || line("X->-<L>-<-X")),
    railway("terminus", || line("X->--<-P]")),
    PASSING_LOOP,
    SIGNALLED_LOOP,
    LINKED_LINE,
    railway("crossover", || crossing_lines(false)),
    CROSSOVER_POINTS,
    railway("crossed diagonals", || crossed_diagonals(false)),
    railway("flyover", || crossing_lines(true)),
];

pub(super) const SIGNAL_ROWS: [Railway; 2] = [SIGNALS_IN_A_ROW, SIGNALS_SIDE_BY_SIDE];

/// why: railways with points, or with several signals along a route.
pub(super) const CAN_FAIL: [Railway; 6] = [
    GROUND_SIGNALS,
    PASSING_LOOP,
    SIGNALLED_LOOP,
    CROSSOVER_POINTS,
    SIGNALS_IN_A_ROW,
    SIGNALS_SIDE_BY_SIDE,
];

/// Where a train is put, or comes in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Entry {
    pub rear: Cell,
    pub front: Cell,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Places {
    pub cells: Vec<Cell>,
    /// why: signals, exits and buffers, where a preferred or automatic route can start or end.
    pub endpoints: Vec<Cell>,
    /// why: points, so `TogglePoints` mostly names something it can act on.
    pub switches: Vec<Cell>,
    /// why: level crossings, so `ToggleCrossing` mostly names one and play reaches hand-lowered crossings.
    pub crossings: Vec<Cell>,
    pub signals: Vec<Cell>,
    pub exits: Vec<Cell>,
    pub entries: Vec<Entry>,
    pub placements: Vec<Entry>,
}

impl Places {
    /// why: a service that enters with nothing to stop it can crash by itself, so safe play leaves that way in out.
    pub fn of(map: &RailMap, safe: bool) -> Self {
        let graph = build_graph(map);
        let mut places = Self::default();
        for node in &graph.nodes.0 {
            let cell = node.cell;
            let towards = |link| {
                step_from(&graph, node.id, link).map(|step| Entry {
                    rear: cell,
                    front: graph[step.node].cell,
                })
            };
            places.cells.push(cell);
            if node.signal_exit.is_some() || node.dead_end.is_some() {
                places.endpoints.push(cell);
            }
            if node.kind == TrackKind::Switch {
                places.switches.push(cell);
            }
            if node.crossing.is_some() {
                places.crossings.push(cell);
            }
            if node.signal_exit.is_some() {
                places.signals.push(cell);
            }
            let ways = node.paths.iter().filter_map(|path| towards(path.exit));
            places.placements.extend(ways);
            if let (TrackKind::Exit, Some(dead_end)) = (node.kind, node.dead_end) {
                places.exits.push(cell);
                places.entries.extend(towards(opposite_link(dead_end)));
            }
        }
        if safe {
            let lies = PerNode(graph.nodes.0.iter().map(|n| n.default_lie).collect());
            places.entries.retain(|entry| {
                start_position(&graph, &lies, entry.rear, entry.front)
                    .is_none_or(|at| protected_ahead(&graph, &lies, &at.segs))
            });
        }
        places
    }
}

/// why: a train obeys signals only, so one with no facing signal before a level
/// crossing runs through it with the barriers up, before a crossed diagonal
/// runs into whatever is on the other, and before points set against it
/// derails, however the rest is signalled.
pub(super) fn protected_ahead(graph: &RailGraph, lies: &PerNode<RailIndex>, segs: &[Seg]) -> bool {
    let mut seen: Vec<NodeId> = Vec::new();
    let mut at = segs.last().copied();
    while let Some(seg) = at.filter(|seg| !seen.contains(&seg.node)) {
        seen.push(seg.node);
        let Some(next) = next_seg(graph, lies, seg) else {
            return true;
        };
        if is_facing_signal(graph, next) {
            return true;
        }
        if graph[next.node].crossing.is_some()
            || diagonal_keys_of(graph, next).next().is_some()
            || lies_against(graph, lies, next)
        {
            return false;
        }
        at = Some(next);
    }
    true
}
