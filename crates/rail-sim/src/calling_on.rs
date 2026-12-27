//! Calling a train on past a red signal to an occupied platform.

use std::collections::BTreeSet;

use indexmap::{IndexMap, IndexSet};
use rail_core::timetable::{Action, Cell};
use rail_core::track::TrackKind;

use crate::crossings::{crossing_open, lower_crossings_on};
use crate::graph::{
    NodeId, RailGraph, RailIndex, Seg, ends_at_buffers, is_facing_signal, leaves_map, node_at,
    occ_key_of, path_of, seg_length,
};
use crate::occupancy::{
    Held, fouled_key, hold, lies_against, next_seg, route_keys, same_seg, train_keys,
};
use crate::route_lock::locked_holder;
use crate::service_index::ServiceIndex;
use crate::types::{
    CommandResult, Route, RouteKind, RunState, SimState, Train, TrainControl, TrainId, TrainStatus,
    Trains, WaitReason,
};

/// why: RailOS only calls on toward a platform within 4 km of the protecting signal.
const CALL_ON_RANGE_M: f64 = 4000.0;

/// why: calling-on authority is capped at 30 km/h, RailOS's restricted speed onto an occupied platform.
pub const CALL_ON_MAX_SPEED_MS: f64 = 30.0 / 3.6;

/// why: the facing train must be waiting to join, reverse, or stay, or it is not a platform the caller may draw onto.
const fn is_allowed_when_facing(action: &Action) -> bool {
    matches!(
        action,
        Action::FinishJoin(_)
            | Action::JoinedBy(_)
            | Action::ChangeDirection(_)
            | Action::FinishRemainHere(_)
    )
}

pub struct CallingOnMatch {
    pub signal_node: NodeId,
    pub route_segs: Vec<Seg>,
}

struct HeldAtRed<'a> {
    train: &'a Train,
    first_ahead: Seg,
    stops: BTreeSet<&'a str>,
}

fn upcoming_stops_before_reversal<'a>(
    services: &'a ServiceIndex,
    train: &Train,
) -> BTreeSet<&'a str> {
    let mut stops = BTreeSet::new();
    let Some(service) = services.get(&train.working.service) else {
        return stops;
    };
    for action in service.actions.iter().skip(train.working.index) {
        match action {
            Action::ChangeDirection(_) => break,
            Action::Stop(stop) => {
                stops.insert(stop.location.as_str());
            }
            _ => {}
        }
    }
    stops
}

fn train_occupancy_map<'a>(
    graph: &RailGraph,
    trains: &'a Trains,
    except: TrainId,
) -> Held<&'a Train> {
    let mut map = Held::new();
    for train in trains.iter().filter(|train| train.id != except) {
        for &seg in &train.segs {
            hold(graph, &mut map, seg, train);
        }
    }
    map
}

fn is_facing_other_train(graph: &RailGraph, other: &Train, seg: Seg) -> bool {
    other
        .segs
        .last()
        .is_some_and(|&front| on_same_rail(graph, front, seg) && !same_seg(front, seg))
}

fn on_same_rail(graph: &RailGraph, a: Seg, b: Seg) -> bool {
    occ_key_of(graph, a) == occ_key_of(graph, b)
}

fn can_accept_blocking_train(
    graph: &RailGraph,
    services: &ServiceIndex,
    other: &Train,
    seg: Seg,
) -> bool {
    if other.segs.is_empty() {
        return false;
    }
    if !is_facing_other_train(graph, other, seg) {
        return true;
    }
    if matches!(other.control, TrainControl::Signaller { .. }) {
        return true;
    }
    services
        .get(&other.working.service)
        .and_then(|service| service.actions.get(other.working.index))
        .is_some_and(is_allowed_when_facing)
}

/// The track that routes hold, by rail.
///
/// why: gathered once for every train held at a red, because a busy railway has many of both.
struct RoutedTrack<'a> {
    /// why: as `route_keys`, which counts routes being set and locked ones too.
    held: Held<&'a Route>,
    /// One way over each rail that a set route takes, and whether another takes it differently.
    ways: Held<(Seg, bool)>,
}

impl<'a> RoutedTrack<'a> {
    fn new(graph: &RailGraph, state: &'a SimState) -> Self {
        let mut ways: Held<(Seg, bool)> = Held::new();
        for &seg in state.routes.iter().flat_map(|route| &route.segs) {
            let key = occ_key_of(graph, seg);
            let way = match ways.get(key) {
                Some((first, mixed)) => (first, mixed || !same_seg(first, seg)),
                None => (seg, false),
            };
            ways.set(key, way);
        }
        Self {
            held: route_keys(graph, state),
            ways,
        }
    }

    /// Whether a set route runs over this rail some other way.
    fn is_used_otherwise(&self, graph: &RailGraph, seg: Seg) -> bool {
        let way = self.ways.get(occ_key_of(graph, seg));
        way.is_some_and(|(first, mixed)| mixed || !same_seg(first, seg))
    }
}

fn route_conflicts(
    state: &SimState,
    graph: &RailGraph,
    routed: &RoutedTrack<'_>,
    seg: Seg,
) -> bool {
    routed.is_used_otherwise(graph, seg) || locked_holder(graph, state, seg).is_some()
}

fn is_eligible_for_calling_on(state: &SimState, train: &Train) -> bool {
    if state.pending.is_some() || train.failed {
        return false;
    }
    if !matches!(train.control, TrainControl::Timetable) || train.working.done {
        return false;
    }
    if train.status != TrainStatus::Waiting
        || train.wait != Some(WaitReason::Signal)
        || train.speed > 0.0
    {
        return false;
    }
    train.working.at.is_none() && !train.segs.is_empty()
}

fn protecting_red_signal(graph: &RailGraph, state: &SimState, lead: Seg) -> Option<Seg> {
    let first_ahead = next_seg(graph, &state.lies, lead)?;
    let calls_on = is_facing_signal(graph, first_ahead)
        && state.aspects[first_ahead.node] == 0
        && !state.calling_on_signals.contains(&first_ahead.node);
    calls_on.then_some(first_ahead)
}

fn is_target_platform_cell(
    graph: &RailGraph,
    cur: Seg,
    lead_station: Option<&str>,
    stops: &BTreeSet<&str>,
) -> bool {
    let node = &graph[cur.node];
    let Some(location) = node.location.as_deref() else {
        return false;
    };
    if Some(location) == lead_station || !stops.contains(location) {
        return false;
    }
    node.kind != TrackKind::Switch
        || path_of(graph, cur).is_some_and(|path| path.rail == RailIndex(0))
}

fn is_step_blocked(
    graph: &RailGraph,
    state: &SimState,
    routed: &RoutedTrack<'_>,
    cur: Seg,
    is_first: bool,
    before_platform: bool,
    fouled: bool,
) -> bool {
    if fouled && before_platform {
        return true;
    }
    if is_first {
        return false;
    }
    if leaves_map(graph, cur) || ends_at_buffers(graph, cur) || is_facing_signal(graph, cur) {
        return true;
    }
    before_platform && route_conflicts(state, graph, routed, cur)
}

fn walk_calling_on_route(
    graph: &RailGraph,
    state: &SimState,
    services: &ServiceIndex,
    routed: &RoutedTrack<'_>,
    at: &HeldAtRed<'_>,
) -> Option<Vec<Seg>> {
    let lead = at.train.segs.last()?;
    let lead_station = graph[lead.node].location.as_deref();
    let others = train_occupancy_map(graph, &state.trains, at.train.id);
    let mut seen = IndexSet::new();
    let mut path: Vec<Seg> = Vec::new();

    let mut ahead = Some(at.first_ahead);
    let mut distance = 0.0;
    let mut platform_index: Option<usize> = None;

    while let Some(cur) = ahead
        && distance <= CALL_ON_RANGE_M
    {
        if !seen.insert(cur) || lies_against(graph, &state.lies, cur) {
            return None;
        }
        if let Some(blocking) = others.get(occ_key_of(graph, cur)) {
            let platform = platform_index?;
            if !can_accept_blocking_train(graph, services, blocking, cur) {
                return None;
            }
            path.truncate(platform + 1);
            return Some(path);
        }
        let is_first = path.is_empty();
        let fouled = fouled_key(graph, &others, cur).is_some()
            || fouled_key(graph, &routed.held, cur).is_some();
        if is_step_blocked(
            graph,
            state,
            routed,
            cur,
            is_first,
            platform_index.is_none(),
            fouled,
        ) {
            return None;
        }
        if platform_index.is_none() && is_target_platform_cell(graph, cur, lead_station, &at.stops)
        {
            platform_index = Some(path.len());
        }

        path.push(cur);
        if !is_first {
            distance += seg_length(graph, cur);
        }
        ahead = next_seg(graph, &state.lies, cur);
    }
    None
}

fn held_at_red<'a>(
    graph: &RailGraph,
    state: &SimState,
    services: &'a ServiceIndex,
    train: &'a Train,
) -> Option<HeldAtRed<'a>> {
    if !is_eligible_for_calling_on(state, train) {
        return None;
    }
    let stops = upcoming_stops_before_reversal(services, train);
    if stops.is_empty() {
        return None;
    }
    let first_ahead = protecting_red_signal(graph, state, *train.segs.last()?)?;
    Some(HeldAtRed {
        train,
        first_ahead,
        stops,
    })
}

/// why: unbroken stretches of `segs` that `held` does not claim, in path order.
fn free_runs(segs: &[Seg], held: impl Fn(Seg) -> bool) -> Vec<Vec<Seg>> {
    segs.split(|&seg| held(seg))
        .filter(|run| !run.is_empty())
        .map(<[Seg]>::to_vec)
        .collect()
}

/// why: which trains may be called on, and where to. Nothing in a step goes by
/// it, so it is worked out when a view or the signaller asks, and never stored.
pub fn calling_on_matches(
    graph: &RailGraph,
    state: &SimState,
    services: &ServiceIndex,
) -> IndexMap<TrainId, CallingOnMatch> {
    let mut matches = IndexMap::new();
    let held: Vec<HeldAtRed<'_>> = state
        .trains
        .iter()
        .filter_map(|train| held_at_red(graph, state, services, train))
        .collect();
    if held.is_empty() {
        return matches;
    }
    let routed = RoutedTrack::new(graph, state);
    for at in &held {
        if let Some(route_segs) = walk_calling_on_route(graph, state, services, &routed, at) {
            matches.insert(
                at.train.id,
                CallingOnMatch {
                    signal_node: at.first_ahead.node,
                    route_segs,
                },
            );
        }
    }
    matches
}

pub fn clear_calling_on_signal(state: &mut SimState, node: NodeId) {
    state.calling_on_signals.retain(|&id| id != node);
}

/// why: the signal must go back to a plain red, or it would still let the train past.
pub fn end_calling_on(state: &mut SimState, train: TrainId) {
    let train = &mut state.trains[train];
    train.calling_on = false;
    if let Some(node) = train.allowed_call_on_node.take() {
        clear_calling_on_signal(state, node);
    }
}

/// why: the red signal does not hold a called-on train, so nothing else keeps it
/// off a crossing whose barriers are still moving. Only the locked path counts;
/// past it, no route is bringing the barriers down.
pub fn cleared_call_on_node(graph: &RailGraph, state: &SimState, train: &Train) -> Option<NodeId> {
    let allowed = train.allowed_call_on_node?;
    let &lead = train.segs.last()?;
    let locked = route_keys(graph, state);
    let mut seen = IndexSet::new();
    let mut ahead = next_seg(graph, &state.lies, lead);
    while let Some(cur) = ahead
        && locked.has(occ_key_of(graph, cur))
        && seen.insert(cur)
    {
        if !crossing_open(graph, state, cur.node) {
            return None;
        }
        ahead = next_seg(graph, &state.lies, cur);
    }
    Some(allowed)
}

pub fn call_on(
    graph: &RailGraph,
    state: &mut SimState,
    services: &ServiceIndex,
    at: Cell,
) -> CommandResult {
    if state.run == RunState::Paused {
        return CommandResult::refused("Cannot call on while paused.");
    }
    let signal = node_at(graph, at).filter(|&node| graph[node].signal_exit.is_some());
    let Some(signal_node) = signal else {
        return CommandResult::refused("There is no signal there.");
    };
    let called = calling_on_matches(graph, state, services)
        .into_iter()
        .find(|(_, found)| found.signal_node == signal_node)
        .map(|(id, found)| (id, found.route_segs));
    let Some((id, route_segs)) = called else {
        return CommandResult::refused("No train can be called on at that signal.");
    };

    if !state.calling_on_signals.contains(&signal_node) {
        state.calling_on_signals.push(signal_node);
    }
    let train = &mut state.trains[id];
    train.calling_on = true;
    train.allowed_call_on_node = Some(signal_node);

    // why: a route already holding part of the path keeps it; each free stretch left over gets its own route, so every cell to the platform is locked.
    let existing_routes = route_keys(graph, state);
    let occupied = train_keys(graph, &state.trains);
    let runs = free_runs(&route_segs, |seg| {
        let key = occ_key_of(graph, seg);
        existing_routes.has(key) || occupied.has(key)
    });
    for segs in runs {
        let route = Route {
            id: format!("R{}", state.next_route_id),
            kind: RouteKind::Unrestricted,
            segs,
        };
        state.next_route_id += 1;
        lower_crossings_on(graph, state, &route);
        state.routes.push(route);
    }
    CommandResult::done()
}

#[cfg(test)]
mod tests;
