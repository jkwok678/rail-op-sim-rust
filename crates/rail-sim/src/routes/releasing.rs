//! Taking routes away: under a train, when one turns round, and when one enters the wrong way.

use super::beyond_route;
use crate::graph::{NodeId, RailGraph, Seg, diagonal_keys_of, is_facing_signal, occ_key_of};
use crate::occupancy::{fouled_key, held_by, next_seg};
use crate::route_lock::route_into;
use crate::types::{Departure, LockedRoute, Route, RouteKind, SimState, TrainId};

/// why: RailOS takes a route away under a train as its front runs onto each
/// cell, so a route starts just ahead of its train and what is left of it can
/// still be cancelled. The train holds the cells it is on by itself. Automatic
/// routes stay set, and their signals step back up behind the train.
pub fn release_up_to(state: &mut SimState, seg: Seg) {
    shorten_up_to(&mut state.routes, &mut state.locked_routes, seg);
}

fn shorten_up_to(routes: &mut Vec<Route>, locked: &mut Vec<LockedRoute>, seg: Seg) {
    shorten_routes(routes, locked, |segs| {
        segs.iter().position(|&s| s == seg).map_or(0, |i| i + 1)
    });
}

/// why: a locked route gives way under a train as a set one does. `by` says how many cells go from its start.
fn shorten_routes(
    routes: &mut Vec<Route>,
    locked: &mut Vec<LockedRoute>,
    by: impl Fn(&[Seg]) -> usize,
) {
    let remains = |route: &mut Route| {
        if route.kind == RouteKind::Auto {
            return true;
        }
        route.segs.drain(..by(&route.segs));
        !route.segs.is_empty()
    };
    routes.retain_mut(remains);
    locked.retain_mut(|lock| remains(&mut lock.route));
}

/// why: a train that appears on a route, instead of running onto it, takes the route away under it all at once.
pub fn release_under(state: &mut SimState, train: TrainId) {
    for &seg in &state.trains[train].segs {
        shorten_up_to(&mut state.routes, &mut state.locked_routes, seg);
    }
}

/// why: a train that turns round will never use the rest of its route, which
/// starts just ahead of it. RailOS removes that up to the next signal. A route
/// that starts at a signal was not this train's yet, so it stays.
pub fn release_on_reversal(graph: &RailGraph, state: &mut SimState, train: TrainId) {
    let front = state.trains[train].segs.last();
    let Some(ahead) = front.and_then(|&front| next_seg(graph, &state.lies, front)) else {
        return;
    };
    shorten_routes(&mut state.routes, &mut state.locked_routes, |segs| {
        if segs.first() != Some(&ahead) {
            return 0;
        }
        let signal = segs.iter().position(|&seg| is_facing_signal(graph, seg));
        signal.unwrap_or(segs.len())
    });
}

/// why: RailOS keeps the wait for a train to run clear beyond an exit with the
/// automatic route it left by, so it goes when any of that route does. A route
/// set there again starts clear.
pub fn forget_departure(departures: &mut Vec<Departure>, route: &Route) {
    if route.kind != RouteKind::Auto {
        return;
    }
    let exit: Option<NodeId> = route.segs.last().map(|last| last.node);
    departures.retain(|departure| Some(departure.exit) != exit);
}

/// Where a route is held: set, or locked.
enum HeldAt {
    Set(usize),
    Locked(usize),
}

fn drop_route(state: &mut SimState, at: HeldAt) -> Route {
    let route = match at {
        HeldAt::Set(i) => state.routes.remove(i),
        HeldAt::Locked(i) => state.locked_routes.remove(i).route,
    };
    forget_departure(&mut state.departures, &route);
    route
}

/// why: RailOS cancels a route, set or locked, that is entered from the wrong
/// end, or from anywhere but its start. An automatic route entered the right
/// way is left set.
pub fn cancel_on_wrong_entry(
    graph: &RailGraph,
    state: &mut SimState,
    seg: Seg,
    from: Option<Seg>,
) -> Option<Route> {
    let key = occ_key_of(graph, seg);
    let set = (0..).map(HeldAt::Set).zip(&state.routes);
    let locks = state.locked_routes.iter().map(|lock| &lock.route);
    let locked = (0..).map(HeldAt::Locked).zip(locks);
    let (at, route, i, here) = set.chain(locked).find_map(|(at, route)| {
        let mut segs = route.segs.iter().enumerate();
        let (i, &here) = segs.find(|&(_, &held)| occ_key_of(graph, held) == key)?;
        Some((at, route, i, here))
    })?;
    let before = i.checked_sub(1).and_then(|i| route.segs.get(i));
    let right_way = here == seg;
    let in_order = before.is_none_or(|&before| from == Some(before));
    if right_way && (in_order || route.kind == RouteKind::Auto) {
        return None;
    }
    Some(drop_route(state, at))
}

/// why: a train on one diagonal closes the one that crosses it, so a route over
/// that cannot stand. The train's own route may cross itself, and is kept.
pub fn cancel_fouled_routes(graph: &RailGraph, state: &mut SimState, seg: Seg) -> bool {
    if diagonal_keys_of(graph, seg).next().is_none() {
        return false;
    }
    let key = occ_key_of(graph, seg);
    let is_fouled = |route: &Route| {
        let held = held_by(graph, &route.segs);
        !held.has(key) && fouled_key(graph, &held, seg).is_some()
    };
    let SimState {
        routes,
        locked_routes,
        departures,
        ..
    } = state;
    let set = routes.extract_if(.., |route| is_fouled(route));
    let locked = locked_routes.extract_if(.., |lock| is_fouled(&lock.route));
    let mut any = false;
    for route in set.chain(locked.map(|lock| lock.route)) {
        forget_departure(departures, &route);
        any = true;
    }
    any
}

/// why: RailOS drops a route once one cell of it is left, so the last points a
/// train is about to reach can be used again. RailOS counts a signal that the
/// route stops short of, and runs routes set end to end together as one, so a
/// cell that leads to a signal or joins another route stays. So does one on a
/// crossing, because its barriers would rise in front of the train.
pub fn drop_single_cells(graph: &RailGraph, state: &mut SimState) {
    if state.pending.is_some() || !state.routes.iter().any(|route| route.segs.len() == 1) {
        return;
    }
    let starts_at = |node| {
        let mut firsts = state.routes.iter().filter_map(|route| route.segs.first());
        firsts.any(|first| first.node == node)
    };
    let stays = |route: &Route| {
        let &[only] = route.segs.as_slice() else {
            return true;
        };
        graph[only.node].crossing.is_some()
            || beyond_route(graph, state, route)
                .is_some_and(|next| is_facing_signal(graph, next) || starts_at(next.node))
            || route_into(graph, state, only).is_some()
    };
    // why: each is judged with all the others still there, so none goes before the last is looked at.
    let kept: Vec<bool> = state.routes.iter().map(stays).collect();
    let mut kept = kept.into_iter();
    state.routes.retain(|_| kept.next().unwrap_or(true));
}
