//! Cancelling a route, or part of one, at a cell.

use std::ops::Range;

use rail_core::timetable::Cell;
use rail_core::track::TrackKind;

use crate::crossings::crossing_changing;
use crate::graph::{NodeId, RailGraph, is_facing_signal, node_at, place_name};
use crate::log::PerformanceLog;
use crate::route_lock::{ALREADY_LOCKED_MESSAGE, lock_required, lock_route, locked_at};
use crate::routes::{ends_by_signal, follows_preferred, forget_departure, is_junction};
use crate::types::{CommandResult, Route, RouteKind, SimState};

/// The cells of a route that a cut takes out.
type Cut = Range<usize>;

/// why: our routes stop short of their end signal and the next route starts on
/// it, where RailOS keeps the end signal in the route. So the last cell of a
/// preferred or automatic one counts as the cell before a signal, and a cut that
/// RailOS makes after a signal is made at the signal here, which goes red.
/// The first row that fits wins, in the order RailOS tries them: start, cell
/// before a signal, signal, cell after a signal, any other cell.
fn cut_at(graph: &RailGraph, state: &SimState, route: &Route, i: usize) -> Cut {
    let end = route.segs.len();
    let signal_at = |n: usize| match route.segs.get(n) {
        Some(&seg) => is_facing_signal(graph, seg),
        None => n == end && follows_preferred(route.kind) && ends_by_signal(graph, state, route),
    };
    let Some(before) = i.checked_sub(1) else {
        return 0..end;
    };
    if signal_at(i + 1) {
        return 0..i + 1;
    }
    if signal_at(i) {
        let next = (i + 1..end).find(|&n| signal_at(n)).unwrap_or(end);
        return i..next;
    }
    if signal_at(before) {
        return before..end;
    }
    i..end
}

/// why: an error is the reason what is left would not be a valid route.
/// What follows a cut always starts on a signal, which is never on points or a
/// flyover, so only the part before it needs checking.
fn check_leftover(graph: &RailGraph, route: &Route, from: usize) -> Result<(), String> {
    let last = from.checked_sub(1).and_then(|last| route.segs.get(last));
    let (Some(last), Some(&next)) = (last, route.segs.get(from)) else {
        return Ok(());
    };
    if is_facing_signal(graph, next) {
        return Ok(());
    }
    let which = match route.kind {
        RouteKind::Auto => "an automatic",
        RouteKind::Preferred => "a preferred",
        RouteKind::Unrestricted if from == 1 => {
            return Err("That would leave only one cell of the route.".to_owned());
        }
        RouteKind::Unrestricted if is_junction(&graph[last.node]) => {
            return Err(
                "That would leave points or crossing tracks at the end of the route.".to_owned(),
            );
        }
        RouteKind::Unrestricted => return Ok(()),
    };
    Err(format!(
        "What is left of {which} route must end at a signal. Cancel from a signal, the cell next to one, or the start."
    ))
}

/// why: these hold whether or not a train is near, so a lock cannot get round them.
fn removal_problem(graph: &RailGraph, state: &SimState, removed: &Route) -> Option<&'static str> {
    if crossing_changing(graph, state, &removed.segs) {
        return Some("The level crossing on that route is still moving.");
    }
    let part_of = Some(&removed.id);
    let mut locks = state.locked_routes.iter();
    locks
        .any(|lock| lock.part_of.as_ref() == part_of)
        .then_some("Part of that route is locked. Wait for the lock to end.")
}

/// why: the old id stays with the part at the rear, so a route that only loses
/// its front keeps its id. Whatever lies beyond a cut in the middle is a new
/// route with its own id. Nothing but the view reads ids.
fn split_route(state: &mut SimState, at: usize, cut: Cut) {
    let Some(route) = state.routes.get_mut(at) else {
        return;
    };
    let tail = route.segs.split_off(cut.end);
    if cut.start == 0 {
        if tail.is_empty() {
            state.routes.remove(at);
        } else {
            route.segs = tail;
        }
        return;
    }
    route.segs.truncate(cut.start);
    if tail.is_empty() {
        return;
    }
    let rest = Route {
        id: format!("R{}", state.next_route_id),
        kind: route.kind,
        segs: tail,
    };
    state.next_route_id += 1;
    state.routes.insert(at + 1, rest);
}

/// why: RailOS looks back for trains from the start when the rear of the route
/// goes, or else from the first cell past the signal that is about to turn red,
/// so that signal still counts as one between the train and the cut.
fn look_back_from(graph: &RailGraph, route: &Route, from: usize) -> usize {
    let mut first = route.segs.get(from).into_iter();
    if from > 0 && first.any(|&first| is_facing_signal(graph, first)) {
        from + 1
    } else {
        from
    }
}

/// why: what a click on one cell takes out, or the reason it takes out nothing. RailOS refuses a click on a flyover, which can carry a route on
/// each level and does not say which one was meant.
fn choose_cut(
    graph: &RailGraph,
    state: &SimState,
    route: &Route,
    id: NodeId,
    i: usize,
) -> Result<Cut, String> {
    if graph[id].kind == TrackKind::Flyover {
        return Err(
            "A route cannot be cancelled from a flyover. Cancel it from elsewhere along it."
                .to_owned(),
        );
    }
    let cut = cut_at(graph, state, route, i);
    if i > 0 && cut == (0..route.segs.len()) {
        return Err(
            "That would cancel the whole route. Right-click its start to do that.".to_owned(),
        );
    }
    check_leftover(graph, route, cut.start)?;
    Ok(cut)
}

/// why: refused while a crossing on the removed part is still moving, or another
/// part of the route is locked. What stays set must be a valid route, so some
/// cuts are refused. A train called on over the route does not stop it, as in
/// RailOS: the train keeps its authority and runs on with no route. Nor does a
/// stopped train on the route. One moving on the removed part or towards it may
/// not stop at a signal that turns red, so then only `lock` cancels it, and
/// holds the removed part. RailOS counts that against the signaller as a SPAD
/// risk.
pub fn cancel_route(
    graph: &RailGraph,
    state: &mut SimState,
    log: &mut PerformanceLog,
    at: Cell,
    lock: bool,
) -> CommandResult {
    let id = node_at(graph, at);
    let found = id.and_then(|id| {
        let mut routes = state.routes.iter().enumerate();
        routes.find_map(|(index, route)| {
            let i = route.segs.iter().position(|seg| seg.node == id)?;
            Some((id, index, route, i))
        })
    });
    let Some((id, index, route, i)) = found else {
        return CommandResult::refused(if locked_at(state, id) {
            ALREADY_LOCKED_MESSAGE
        } else {
            "There is no route there."
        });
    };
    let cut = match choose_cut(graph, state, route, id, i) {
        Ok(cut) => cut,
        Err(reason) => return CommandResult::refused(reason),
    };
    let removed = Route {
        id: route.id.clone(),
        kind: route.kind,
        segs: route.segs.get(cut.clone()).unwrap_or_default().to_vec(),
    };
    if let Some(problem) = removal_problem(graph, state, &removed) {
        return CommandResult::refused(problem);
    }
    let from = look_back_from(graph, route, cut.start);
    let must_lock = lock_required(graph, state, route, &removed.segs, from);
    if must_lock && cut.start > 0 && cut.end < route.segs.len() {
        return CommandResult::refused(
            "A moving train is too close to cancel only as far as the next signal. Cancel from the cell after the signal to lock the rest of the route.",
        );
    }
    if must_lock && !lock {
        return CommandResult {
            can_lock: true,
            ..CommandResult::refused("A moving train is on that route or coming towards it.")
        };
    }
    forget_departure(&mut state.departures, route);
    split_route(state, index, cut);
    if !must_lock {
        return CommandResult::done();
    }
    state.counters.spad_risks += 1.0;
    log.error(
        state.time,
        format!(
            "SPAD RISK: signals reset ahead of a train, route cancelled at {}",
            place_name(&graph[id])
        ),
    );
    lock_route(state, removed)
}

#[cfg(test)]
mod tests;
