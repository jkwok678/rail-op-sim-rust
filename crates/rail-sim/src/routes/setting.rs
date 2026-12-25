//! Setting routes: one the signaller asks for, or every automatic one there can be.

use indexmap::IndexSet;
use rail_core::timetable::Cell;
use rail_core::track::TrackKind;

use super::finding::{find_route, start_segs};
use super::points::points_fail;
use super::search::SEARCH_LIMIT;
use super::{announced, prefers};
use crate::context::RunnerContext;
use crate::crossings::lower_crossings_on;
use crate::failures::signal_fails;
use crate::graph::{
    NodeId, RailGraph, Seg, Step, diagonal_keys_of, ends_at_buffers, is_facing_signal, leaves_map,
    node_at, occ_key_of, step_from,
};
use crate::occupancy::{Held, holder_of, paths_from, route_keys, train_keys};
use crate::types::{CommandResult, PendingRoute, Route, RouteKind, RunState, SimState};

/// why: timetable seconds a route spends setting before it locks the rails. Below ×1 it is shortened to keep the real time, as in RailOS.
const SIGNALS_DELAY: f64 = 0.5;
/// why: moving points take longer to set than signals alone.
const POINTS_DELAY: f64 = 2.5;

/// why: RailOS rolls from the far end back and passes over the last signal it
/// finds, which does not change. Where a route ends at a signal that is the end
/// one, which our routes stop short of.
fn signals_along_fail(ctx: &mut RunnerContext<'_>, segs: &[Seg], to: Cell) -> Option<String> {
    let graph = ctx.graph;
    let stops_short = segs.last().map(|last| last.node) != node_at(graph, to);
    segs.iter()
        .rev()
        .filter(|&&seg| is_facing_signal(graph, seg))
        .skip(usize::from(!stops_short))
        .find_map(|seg| signal_fails(ctx, seg.node))
}

fn new_route(state: &mut SimState, kind: RouteKind, segs: Vec<Seg>) -> Route {
    let id = format!("R{}", state.next_route_id);
    state.next_route_id += 1;
    Route { id, kind, segs }
}

/// why: outside prestart the route stays pending for the setting delay, longer
/// when points must move, so a train can still be refused if it occupies the
/// rails before the route locks.
pub fn set_route(
    ctx: &mut RunnerContext<'_>,
    from: Cell,
    to: Cell,
    kind: RouteKind,
    via: &[Cell],
) -> CommandResult {
    let graph = ctx.graph;
    if ctx.state.run == RunState::Paused {
        return CommandResult::refused("Routes cannot be set while paused.");
    }
    if ctx.state.pending.is_some() {
        return CommandResult::refused("Wait for the last route to finish setting.");
    }
    let found = match find_route(graph, ctx.state, from, to, via, kind) {
        Ok(found) => found,
        Err(reason) => return CommandResult::refused(reason),
    };
    if let Some(message) = signals_along_fail(ctx, &found.segs, to) {
        return announced(message);
    }
    for &(node, _) in &found.lies {
        if let Some(message) = points_fail(ctx, node, "during route setting") {
            return announced(message);
        }
    }
    let state = &mut *ctx.state;
    let route = new_route(state, kind, found.segs);
    let delay = match state.run {
        RunState::Prestart => 0.0,
        RunState::Running | RunState::Paused if !found.lies.is_empty() => POINTS_DELAY,
        RunState::Running | RunState::Paused => SIGNALS_DELAY,
    };
    state.pending = Some(PendingRoute {
        route,
        commit_at: state.time + delay * state.speed.min(1.0),
        lies: found.lies,
    });
    if delay == 0.0 {
        commit_pending_route(graph, state);
    }
    CommandResult::done()
}

/// why: a train that occupied the rails while the route was setting abandons it, as RailOS does.
pub fn commit_pending_route(graph: &RailGraph, state: &mut SimState) {
    let now = state.time + 1e-9;
    let Some(PendingRoute { route, lies, .. }) =
        state.pending.take_if(|pending| now >= pending.commit_at)
    else {
        return;
    };
    let trains = train_keys(graph, &state.trains);
    let mut segs = route.segs.iter();
    if segs.any(|&seg| holder_of(graph, &trains, seg).is_some()) {
        return;
    }
    for (node, rail) in lies {
        state.lies[node] = rail;
    }
    lower_crossings_on(graph, state, &route);
    state.routes.push(route);
}

/// why: only sections with no choice are set. Points, a crossing, a diagonal
/// that another crosses, buffers, an unpaired linked track, or track preferred
/// both ways would lock out other traffic, so those stay for the signaller. Nothing moves, so they set at once.
pub fn set_all_auto_routes(graph: &RailGraph, state: &mut SimState) -> CommandResult {
    if state.run == RunState::Paused {
        return CommandResult::refused("Routes cannot be set while paused.");
    }
    let sections = plain_sections(graph, state);
    let set = sections.len();
    for segs in sections {
        let route = new_route(state, RouteKind::Auto, segs);
        state.routes.push(route);
    }
    if set == 0 {
        return CommandResult::refused("No automatic routes left to set.");
    }
    let s = if set == 1 { "" } else { "s" };
    CommandResult::done_saying(format!("Set {set} automatic route{s}."))
}

fn plain_sections(graph: &RailGraph, state: &SimState) -> Vec<Vec<Seg>> {
    let trains = train_keys(graph, &state.trains);
    let routes = route_keys(graph, state);
    let mut taken = Held::new();
    let mut sections = Vec::new();
    for node in &graph.nodes.0 {
        let Ok(starts) = start_segs(node, RouteKind::Auto) else {
            continue;
        };
        let free = |seg| {
            let key = occ_key_of(graph, seg);
            !trains.has(key) && !routes.has(key) && !taken.has(key)
        };
        let Some(segs) = plain_auto_route(graph, starts.first, free) else {
            continue;
        };
        for &seg in &segs {
            taken.set(occ_key_of(graph, seg), ());
        }
        sections.push(segs);
    }
    sections
}

fn plain_seg(graph: &RailGraph, seg: Seg, free: impl Fn(Seg) -> bool) -> bool {
    let node = &graph[seg.node];
    let needs_choosing = matches!(node.kind, TrackKind::Switch | TrackKind::Crossover);
    let two_way = || prefers(node, seg.exit, seg.entry);
    !needs_choosing
        && node.crossing.is_none()
        && diagonal_keys_of(graph, seg).next().is_none()
        && prefers(node, seg.entry, seg.exit)
        && !two_way()
        && free(seg)
}

/// why: `None` when the preferred ways are none or more than one, so an automatic route is not guessing.
fn sole_way_on(graph: &RailGraph, step: Step) -> Option<Seg> {
    let node = &graph[step.node];
    let mut ways = paths_from(graph, step.node, step.entry)
        .filter(|path| prefers(node, path.entry, path.exit));
    let way = ways.next()?;
    ways.next().is_none().then_some(Seg {
        node: step.node,
        entry: way.entry,
        exit: way.exit,
    })
}

/// why: `None` unless the section is plain all the way, so a doubtful section is left unset.
fn plain_auto_route(graph: &RailGraph, start: Seg, free: impl Fn(Seg) -> bool) -> Option<Vec<Seg>> {
    if !plain_seg(graph, start, &free) {
        return None;
    }
    let mut segs = vec![start];
    let mut seen: IndexSet<NodeId> = IndexSet::from([start.node]);
    let mut current = start;
    while segs.len() < SEARCH_LIMIT {
        if leaves_map(graph, current) {
            return Some(segs);
        }
        if ends_at_buffers(graph, current) {
            return None;
        }
        let next = sole_way_on(graph, step_from(graph, current.node, current.exit)?)?;
        if is_facing_signal(graph, next) {
            return Some(segs);
        }
        if !seen.insert(next.node) || !plain_seg(graph, next, &free) {
            return None;
        }
        segs.push(next);
        current = next;
    }
    None
}
