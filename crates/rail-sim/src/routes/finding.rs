//! Where a route may start, which way it goes, and why there is none.

use std::iter::once;

use rail_core::timetable::Cell;
use rail_core::track::{TrackKind, opposite_link};

use super::search::{Goal, Search};
use super::{follows_preferred, is_junction, prefers};
use crate::crossings::{crossing_changing, is_moving};
use crate::failures::has_failed;
use crate::graph::{GraphNode, NodeId, RailGraph, RailIndex, Seg, node_at, occ_key_of, path_of};
use crate::occupancy::{Held, fouled_key, holder_of, lies_against, route_keys, train_keys};
use crate::route_lock::{LOCKED_MESSAGE, held_message, is_locked};
use crate::types::{CommandResult, Route, RouteKind, SimState, TrainId};

pub struct RouteFound {
    pub segs: Vec<Seg>,
    pub lies: Vec<(NodeId, RailIndex)>,
}

/// The ways a route may start on a node, of which there is at least one.
pub struct Starts {
    pub first: Seg,
    others: Vec<Seg>,
}

/// why: signals start facing the way they protect, buffers and exits start
/// heading into the railway, and an unrestricted route may start either way
/// on a plain cell. An error is the reason it may not start here.
pub fn start_segs(node: &GraphNode, kind: RouteKind) -> Result<Starts, &'static str> {
    if node.crossing.is_some() {
        return Err("A route cannot start on a level crossing.");
    }
    if !follows_preferred(kind) {
        if is_junction(node) {
            return Err("A route cannot start on points or a crossing.");
        }
        return through_segs(node);
    }
    let only = |entry, exit| Starts {
        first: Seg {
            node: node.id,
            entry,
            exit,
        },
        others: Vec::new(),
    };
    if let Some(signal_exit) = node.signal_exit {
        return node
            .paths
            .iter()
            .find(|path| path.exit == signal_exit)
            .filter(|path| prefers(node, path.entry, path.exit))
            .map(|path| only(path.entry, path.exit))
            .ok_or("That signal does not face along a preferred direction.");
    }
    let Some(dead) = node.dead_end.filter(|_| node.kind != TrackKind::Linked) else {
        return Err("A route must start at a signal, buffers or an exit.");
    };
    if kind == RouteKind::Auto && node.kind == TrackKind::Buffer {
        return Err("An automatic signals route cannot start at buffers.");
    }
    Ok(only(dead, opposite_link(dead)))
}

fn through_segs(node: &GraphNode) -> Result<Starts, &'static str> {
    let mut segs = node.paths.iter().map(|path| Seg {
        node: node.id,
        entry: path.entry,
        exit: path.exit,
    });
    let first = segs.next().ok_or("There is no way through that track.")?;
    Ok(Starts {
        first,
        others: segs.collect(),
    })
}

pub fn check_route_start(
    graph: &RailGraph,
    state: &SimState,
    at: Cell,
    kind: RouteKind,
) -> CommandResult {
    let Some(id) = node_at(graph, at) else {
        return CommandResult::refused("There is no track there.");
    };
    match start_segs(&graph[id], kind) {
        Err(reason) => CommandResult::refused(reason),
        Ok(starts) => match blocked_reason(graph, state, starts.first) {
            Some(reason) => CommandResult::refused(reason),
            None => CommandResult::done(),
        },
    }
}

fn blocked_reason(graph: &RailGraph, state: &SimState, seg: Seg) -> Option<String> {
    let key = occ_key_of(graph, seg);
    let trains = train_keys(graph, &state.trains);
    let routes = route_keys(graph, state);
    if trains.has(key) {
        return Some("There is a train in the way.".to_owned());
    }
    if let Some(holder) = routes.get(key) {
        let otherwise = "There is already a route there.";
        return Some(held_message(state, Some(holder), otherwise));
    }
    if fouled_key(graph, &trains, seg).is_some() {
        return Some("There is a train on the track that crosses there.".to_owned());
    }
    fouled_key(graph, &routes, seg).map(|fouled| {
        held_message(
            state,
            routes.get(fouled),
            "There is a route over the track that crosses there.",
        )
    })
}

/// What stops a route, and the search it stops.
struct Finder<'a> {
    graph: &'a RailGraph,
    state: &'a SimState,
    trains: Held<TrainId>,
    routes: Held<&'a Route>,
    search: Search<'a>,
}

/// why: each step must be free of trains, other routes and, as in RailOS,
/// crossings whose barriers are moving. Preferred routes follow preferred
/// directions and stop short of the end signal, so the next route can start on
/// it. An error is the reason there is no route.
pub fn find_route(
    graph: &RailGraph,
    state: &SimState,
    from: Cell,
    to: Cell,
    via: &[Cell],
    kind: RouteKind,
) -> Result<RouteFound, String> {
    let (Some(start), Some(end)) = (node_at(graph, from), node_at(graph, to)) else {
        return Err("There is no track there.".to_owned());
    };
    if start == end {
        return Err("A route must end somewhere else.".to_owned());
    }
    if graph[end].crossing.is_some() {
        return Err("A route cannot end on a level crossing.".to_owned());
    }
    let vias = via_nodes(graph, via, start, end)?;
    let starts = start_segs(&graph[start], kind)?;

    let mut finder = Finder {
        graph,
        state,
        trains: train_keys(graph, &state.trains),
        routes: route_keys(graph, state),
        search: Search {
            graph,
            lies: &state.lies,
            kind,
            starts: Vec::new(),
            goal: Goal { end, vias },
        },
    };
    let first = starts.first;
    let open: Vec<Seg> = once(first)
        .chain(starts.others)
        .filter(|&seg| finder.unheld(seg))
        .collect();
    if open.is_empty() {
        return Err(blocked_reason(graph, state, first).unwrap_or_default());
    }
    finder.search.starts = open;

    let free = |seg| finder.unheld(seg) && !crossing_changing(graph, state, &[seg]);
    if let Some(segs) = finder.find(free, false) {
        return Ok(with_lies(graph, state, segs));
    }
    if !state.failures.is_empty() && finder.search.run(free, false).is_some() {
        return Err("Points on that route have failed.".to_owned());
    }
    if kind == RouteKind::Auto && finder.find(|seg| finder.unheld(seg), true).is_some() {
        return Err("An automatic signals route cannot pass over a level crossing.".to_owned());
    }
    Err(finder
        .held_reason()
        .unwrap_or_else(|| no_route_reason(kind, !via.is_empty()))
        .to_owned())
}

impl Finder<'_> {
    fn unheld(&self, seg: Seg) -> bool {
        holder_of(self.graph, &self.trains, seg).is_none()
            && holder_of(self.graph, &self.routes, seg).is_none()
    }

    /// why: failed points cannot move, so every search but the one that asks about them goes by how they lie.
    fn find(&self, may_use: impl Fn(Seg) -> bool, over_crossings: bool) -> Option<Vec<Seg>> {
        self.search.run(
            |seg| may_use(seg) && !self.stuck_against(seg),
            over_crossings,
        )
    }

    fn stuck_against(&self, seg: Seg) -> bool {
        has_failed(self.state, seg.node) && lies_against(self.graph, &self.state.lies, seg)
    }

    /// why: searches again with one kind of obstacle let through at a time, so the refusal names the one in the way. `None` when none of them is.
    fn held_reason(&self) -> Option<&'static str> {
        let Self {
            graph,
            state,
            trains,
            routes,
            ..
        } = self;
        if state.crossings.iter().any(is_moving)
            && self.find(|seg| self.unheld(seg), false).is_some()
        {
            return Some(
                "A level crossing on that route is still moving. Try again when its barriers stop.",
            );
        }
        let ignoring_locks = |seg| {
            holder_of(graph, trains, seg).is_none()
                && holder_of(graph, routes, seg).is_none_or(|holder| is_locked(state, holder))
        };
        if !state.locked_routes.is_empty() && self.find(ignoring_locks, false).is_some() {
            return Some(LOCKED_MESSAGE);
        }
        let cell_free = |seg| {
            let key = occ_key_of(graph, seg);
            !trains.has(key) && !routes.has(key)
        };
        self.find(cell_free, false)
            .map(|_| "That route crosses track held by another route or a train.")
    }
}

const fn no_route_reason(kind: RouteKind, has_vias: bool) -> &'static str {
    match (has_vias, follows_preferred(kind)) {
        (true, true) => {
            "No route through those via points: it must follow preferred directions through each in turn."
        }
        (true, false) => {
            "No route through those via points without running over the same track twice."
        }
        (false, true) => {
            "No route that way: it must follow preferred directions to a signal, buffers or an exit."
        }
        (false, false) => "No route between those two places.",
    }
}

/// why: an error is the reason the via points cannot steer a route.
fn via_nodes(
    graph: &RailGraph,
    via: &[Cell],
    start: NodeId,
    end: NodeId,
) -> Result<Vec<NodeId>, &'static str> {
    let mut ids = Vec::with_capacity(via.len());
    for &cell in via {
        let id = node_at(graph, cell).ok_or("There is no track at that via point.")?;
        if id == start || id == end || ids.contains(&id) {
            return Err(
                "Each via point must be a different track from the start, the end and each other.",
            );
        }
        ids.push(id);
    }
    Ok(ids)
}

fn with_lies(graph: &RailGraph, state: &SimState, segs: Vec<Seg>) -> RouteFound {
    let lies = segs
        .iter()
        .filter(|seg| graph[seg.node].kind == TrackKind::Switch)
        .filter_map(|&seg| Some((seg.node, path_of(graph, seg)?.rail)))
        .filter(|&(node, rail)| rail.0 >= 0 && state.lies[node] != rail)
        .collect();
    RouteFound { segs, lies }
}
