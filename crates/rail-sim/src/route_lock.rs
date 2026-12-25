//! Approach locking: holding a route cancelled in front of a moving train.
//!
//! why: after RailOS. A route cancelled in front of a moving
//! train stays held for two minutes, so nothing else can use its track and no
//! points move in front of a train that runs on. A lock lives apart from
//! `SimState::routes`, so the signals never see it and none can clear along it.
//! Otherwise a train treats it as a set route: it gives way under a train that
//! runs along it, and goes altogether when one enters it the wrong way.

use crate::graph::{NodeId, RailGraph, Seg, is_facing_signal, occ_key_of, step_from};
use crate::occupancy::{hold_routes, holder_of, train_keys};
use crate::types::{CommandResult, LockedRoute, Route, SimState, Train};

/// why: RailOS releases a locked route after two minutes of timetable time.
const LOCK_S: f64 = 120.0;

/// why: RailOS takes a train this many running signals back to have room to stop.
const SIGNALS_TO_STOP: usize = 3;

pub const LOCKED_MESSAGE: &str =
    "That track is locked for two minutes after a route was cancelled.";

pub const ALREADY_LOCKED_MESSAGE: &str = "That route is already locked.";

/// why: a locked route still leads a train on, so it counts as much as a set one.
pub fn route_into<'a>(graph: &RailGraph, state: &'a SimState, seg: Seg) -> Option<&'a Route> {
    let before = step_from(graph, seg.node, seg.entry).map(|step| (step.node, step.entry));
    let locked = state.locked_routes.iter().map(|lock| &lock.route);
    state
        .routes
        .iter()
        .chain(locked)
        .find(|route| route.segs.last().map(|last| (last.node, last.exit)) == before)
}

/// why: back from one cell of a route to its start, then through each route that leads into it.
fn cells_back<'a>(
    graph: &'a RailGraph,
    state: &'a SimState,
    route: &'a Route,
    from: usize,
) -> impl Iterator<Item = Seg> + 'a {
    let mut seen: Vec<&str> = Vec::new();
    let leading = std::iter::successors(Some(route), move |current| {
        seen.push(&current.id);
        let before = route_into(graph, state, *current.segs.first()?)?;
        (!seen.contains(&before.id.as_str())).then_some(before)
    });
    let ends = std::iter::once(from + 1).chain(std::iter::repeat(usize::MAX));
    leading
        .zip(ends)
        .flat_map(|(route, end)| route.segs.iter().take(end).rev().copied())
}

/// why: RailOS asks for a lock when a moving train is on the part cancelled, or
/// is coming towards it along this route or the ones that lead into it. A train
/// stopped, a red signal, or three running signals in between protect it. So
/// does having no route: a train off any route is already at its own risk,
/// unless it is on the last cell before one. `from` is the cell to look back
/// from, which for a cut after a signal is just past that signal.
pub fn lock_required(
    graph: &RailGraph,
    state: &SimState,
    route: &Route,
    removed: &[Seg],
    from: usize,
) -> bool {
    let moving = || state.trains.iter().filter(|train| train.speed > 0.0);
    let under_way = train_keys(graph, moving());
    if removed
        .iter()
        .any(|&seg| under_way.has(occ_key_of(graph, seg)))
    {
        return true;
    }
    let mut fronts = moving().filter_map(front);
    let occupied = train_keys(graph, &state.trains);
    let mut signals = 0;
    let mut rearmost = None;
    for seg in cells_back(graph, state, route, from) {
        if occupied.has(occ_key_of(graph, seg)) {
            return fronts.any(|front| front == seg);
        }
        if is_facing_signal(graph, seg) {
            signals += 1;
            if state.aspects[seg.node] == 0 || signals == SIGNALS_TO_STOP {
                return false;
            }
        }
        rearmost = Some(seg);
    }
    rearmost
        .and_then(|seg| step_from(graph, seg.node, seg.entry))
        .is_some_and(|before| {
            fronts.any(|front| front.node == before.node && front.exit == before.entry)
        })
}

fn front(train: &Train) -> Option<Seg> {
    train.segs.last().copied()
}

/// why: the caller has already taken `removed` out of the state's routes. It gets an
/// id of its own, because it may be part of a route whose rest keeps the old one.
/// `part_of` keeps that old id, so the rest cannot be cancelled while this holds.
pub fn lock_route(state: &mut SimState, removed: Route) -> CommandResult {
    let id = format!("R{}", state.next_route_id);
    state.next_route_id += 1;
    let part_of = Some(removed.id);
    state.locked_routes.push(LockedRoute {
        route: Route {
            id,
            kind: removed.kind,
            segs: removed.segs,
        },
        release_at: state.time + LOCK_S,
        part_of,
    });
    CommandResult::done_saying("Route cancelled and locked for two minutes.")
}

pub fn release_locks(state: &mut SimState) {
    let now = state.time + 1e-9;
    state.locked_routes.retain(|lock| now < lock.release_at);
}

pub fn is_locked(state: &SimState, route: &Route) -> bool {
    state
        .locked_routes
        .iter()
        .any(|lock| lock.route.id == route.id)
}

pub fn locked_at(state: &SimState, node: Option<NodeId>) -> bool {
    let mut segs = state.locked_routes.iter().flat_map(|lock| &lock.route.segs);
    segs.any(|seg| Some(seg.node) == node)
}

/// why: the lock's own rails and crossed diagonals, so a segment on either is held.
pub fn locked_holder<'a>(graph: &RailGraph, state: &'a SimState, seg: Seg) -> Option<&'a Route> {
    if state.locked_routes.is_empty() {
        return None;
    }
    let held = hold_routes(graph, state.locked_routes.iter().map(|lock| &lock.route));
    holder_of(graph, &held, seg)
}

/// why: the same refusal as any held route, except when the holder is a lock, which says so.
pub fn held_message(state: &SimState, holder: Option<&Route>, otherwise: &str) -> String {
    if holder.is_some_and(|route| is_locked(state, route)) {
        LOCKED_MESSAGE.to_owned()
    } else {
        otherwise.to_owned()
    }
}

#[cfg(test)]
mod tests;
