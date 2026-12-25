//! Level crossings: lowering the barriers for a route or by hand, and raising them again.

use rail_core::timetable::Cell;

use crate::graph::{LevelCrossing, NodeId, RailGraph, Seg, node_at};
use crate::log::PerformanceLog;
use crate::occupancy::{route_keys, train_keys};
use crate::route_lock::held_message;
use crate::types::{BarrierState, CommandResult, CrossingState, Route, RunState, SimState};

/// why: RailOS takes 30 seconds of timetable time to lower the barriers.
const LOWER_S: f64 = 30.0;
/// why: raising is quicker than lowering, so the road reopens in 10 seconds.
const RAISE_S: f64 = 10.0;
/// why: once a train has crossed, only down-time past three minutes counts as excess.
const ALLOWANCE_S: f64 = 180.0;
/// why: slower than 1 km/h is not a strike on the road.
const STRIKE_SPEED_MS: f64 = 1.0 / 3.6;

pub fn initial_crossings(graph: &RailGraph) -> Vec<CrossingState> {
    let up = CrossingState {
        barriers: BarrierState::Up,
        change_at: 0.0,
        down_since: 0.0,
        train_seen: false,
        manual: false,
        warned: false,
    };
    vec![up; graph.crossings.len()]
}

/// why: before the clock starts the barriers move at once. Below ×1 the same
/// real time is kept by shortening the timetable seconds.
fn change_time(run: RunState, speed: f64, seconds: f64) -> f64 {
    match run {
        RunState::Prestart => 0.0,
        RunState::Running | RunState::Paused => seconds * speed.min(1.0),
    }
}

fn crossing_at<'a>(
    graph: &RailGraph,
    state: &'a SimState,
    node: NodeId,
) -> Option<&'a CrossingState> {
    state.crossings.get(graph[node].crossing?)
}

/// why: the railway is closed until the barriers are down, including while they are moving.
pub fn crossing_open(graph: &RailGraph, state: &SimState, node: NodeId) -> bool {
    crossing_at(graph, state, node).is_none_or(|crossing| crossing.barriers == BarrierState::Down)
}

pub fn is_moving(crossing: &CrossingState) -> bool {
    match crossing.barriers {
        BarrierState::Lowering | BarrierState::Raising => true,
        BarrierState::Up | BarrierState::Down => false,
    }
}

pub fn crossing_changing(graph: &RailGraph, state: &SimState, segs: &[Seg]) -> bool {
    segs.iter()
        .any(|seg| crossing_at(graph, state, seg.node).is_some_and(is_moving))
}

pub fn lower_crossings_on(graph: &RailGraph, state: &mut SimState, route: &Route) {
    let change_at = state.time + change_time(state.run, state.speed, LOWER_S);
    for seg in &route.segs {
        let index = graph[seg.node].crossing;
        let Some(crossing) = index.and_then(|index| state.crossings.get_mut(index)) else {
            continue;
        };
        match crossing.barriers {
            BarrierState::Down | BarrierState::Lowering => {}
            BarrierState::Up | BarrierState::Raising => {
                crossing.barriers = BarrierState::Lowering;
                crossing.change_at = change_at;
            }
        }
    }
    finish_changes(state);
}

fn finish_changes(state: &mut SimState) {
    for crossing in &mut state.crossings {
        if state.time + 1e-9 < crossing.change_at {
            continue;
        }
        match crossing.barriers {
            BarrierState::Lowering => {
                crossing.barriers = BarrierState::Down;
                crossing.down_since = state.time;
                crossing.train_seen = false;
                crossing.warned = false;
            }
            BarrierState::Raising => {
                crossing.barriers = BarrierState::Up;
                crossing.manual = false;
            }
            BarrierState::Up | BarrierState::Down => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Usage {
    train_on: bool,
    routed: bool,
}

/// why: one place decides when barriers may rise by themselves, so a new reason to hold them down is added here.
fn may_rise_by_itself(crossing: &CrossingState, usage: Usage) -> bool {
    !crossing.manual && !usage.train_on && !usage.routed
}

fn start_raising(state: &mut SimState, index: usize) {
    let Some(crossing) = state.crossings.get_mut(index) else {
        return;
    };
    let allowed = if crossing.train_seen {
        ALLOWANCE_S
    } else {
        0.0
    };
    let excess = state.time - crossing.down_since - allowed;
    if excess > 0.0 {
        state.counters.excess_lc_down_mins += excess / 60.0;
    }
    crossing.barriers = BarrierState::Raising;
    crossing.change_at = state.time + change_time(state.run, state.speed, RAISE_S);
}

fn keys_of<'a>(graph: &'a RailGraph, lc: &'a LevelCrossing) -> impl Iterator<Item = u32> + 'a {
    lc.nodes.iter().flat_map(|&id| graph[id].occ_keys)
}

/// What is on each crossing whose barriers are down.
fn uses(graph: &RailGraph, state: &SimState) -> Vec<(usize, Usage)> {
    let down = |crossing: &CrossingState| crossing.barriers == BarrierState::Down;
    // why: nearly every step has all barriers up, and what is held need not be worked out for them.
    if !state.crossings.iter().any(down) {
        return Vec::new();
    }
    let trains = train_keys(graph, &state.trains);
    let routes = route_keys(graph, state);
    graph
        .crossings
        .iter()
        .zip(&state.crossings)
        .enumerate()
        .filter(|(_, (_, crossing))| down(crossing))
        .map(|(index, (lc, _))| {
            let usage = Usage {
                train_on: keys_of(graph, lc).any(|key| trains.has(key)),
                routed: keys_of(graph, lc).any(|key| routes.has(key)),
            };
            (index, usage)
        })
        .collect()
}

pub fn work_crossings(graph: &RailGraph, state: &mut SimState, log: &mut PerformanceLog) {
    finish_changes(state);
    for (index, usage) in uses(graph, state) {
        let (Some(crossing), Some(lc)) =
            (state.crossings.get_mut(index), graph.crossings.get(index))
        else {
            continue;
        };
        if usage.train_on {
            crossing.train_seen = true;
        }
        let forgotten = crossing.manual && !usage.train_on && !usage.routed;
        if forgotten && !crossing.warned {
            warn_forgotten(graph, state.time, log, lc);
        }
        crossing.warned = forgotten;
        if may_rise_by_itself(crossing, usage) {
            start_raising(state, index);
        }
    }
    finish_changes(state);
}

/// why: RailOS flashes a hand-lowered crossing nobody uses as a reminder. Once per spell, not every step.
fn warn_forgotten(graph: &RailGraph, time: f64, log: &mut PerformanceLog, lc: &LevelCrossing) {
    let place = lc.nodes.first().map_or_else(String::new, |&first| {
        let Cell { gx, gy } = graph[first].cell;
        format!(" at {gx}, {gy}")
    });
    log.warning(
        time,
        format!(
            "The level crossing{place} was lowered by hand and has no route or train over it. Click it to raise it."
        ),
    );
}

/// why: RailOS lowers an idle crossing by hand, or raises one it lowered that way.
/// A crossing lowered for a route rises by itself, so clicking it does nothing.
pub fn toggle_crossing(graph: &RailGraph, state: &mut SimState, at: Cell) -> CommandResult {
    let found = node_at(graph, at).and_then(|id| {
        let index = graph[id].crossing?;
        Some((index, graph.crossings.get(index)?))
    });
    let Some((index, lc)) = found else {
        return CommandResult::refused("That is not a level crossing.");
    };
    let Some(crossing) = state.crossings.get_mut(index) else {
        return CommandResult::refused("That is not a level crossing.");
    };
    if state.run == RunState::Paused {
        return CommandResult::refused("Level crossings cannot be changed while paused.");
    }
    if is_moving(crossing) {
        return CommandResult::refused("That level crossing is still moving.");
    }
    if crossing.barriers == BarrierState::Up {
        crossing.manual = true;
        crossing.barriers = BarrierState::Lowering;
        crossing.change_at = state.time + change_time(state.run, state.speed, LOWER_S);
        finish_changes(state);
        return CommandResult::done();
    }
    if !crossing.manual {
        return CommandResult::refused(
            "That level crossing was lowered for a route. It rises by itself.",
        );
    }
    let trains = train_keys(graph, &state.trains);
    if keys_of(graph, lc).any(|key| trains.has(key)) {
        return CommandResult::refused("A train is on that level crossing.");
    }
    let routes = route_keys(graph, state);
    if let Some(holder) = keys_of(graph, lc).find_map(|key| routes.get(key)) {
        return CommandResult::refused(held_message(
            state,
            Some(holder),
            "A route is set over that level crossing.",
        ));
    }
    start_raising(state, index);
    finish_changes(state);
    CommandResult::done()
}

pub fn hits_road_traffic(graph: &RailGraph, state: &SimState, seg: Seg, speed: f64) -> bool {
    speed > STRIKE_SPEED_MS && !crossing_open(graph, state, seg.node)
}

#[cfg(test)]
mod tests;
