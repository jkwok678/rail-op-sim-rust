//! A session saved part way through.

use indexmap::IndexSet;
use serde::{Deserialize, Deserializer, Serialize};

use crate::clock::{SIM_DT, clock_speed_log_text};
use crate::failures::failure_kind;
use crate::graph::{
    NodeId, RailGraph, Seg, Step, is_facing_signal, path_of, seg_length, step_from,
};
use crate::types::{LogLine, MaxLateness, SignallerOrder, SimState, Train, TrainControl};

/// why: a session saved mid-run must come back exactly, so the snapshot is the
/// engine's own state plus the log already shown. It is checked on the way in,
/// because it is read back from storage that another build may have written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSnapshot {
    pub state: SimState,
    pub log: Vec<LogLine>,
    /// why: the log is cut, so the greatest lateness of the lines left out is kept here.
    pub max_lateness: MaxLateness,
    /// why: true once lines have been cut from the front of the log, so a file made from it can say the start is missing.
    pub log_cut: bool,
}

/// why: matches the operate panel's own limit, so a long session does not grow every save.
pub const SNAPSHOT_LOG_LIMIT: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidSnapshotError {
    #[error("The saved session is not usable. {0}")]
    NotUsable(String),
    #[error("The saved session belongs to a different railway.")]
    DifferentRailway,
}

/// Reads a snapshot from any format, such as a `serde_json::Value`.
pub fn parse_engine_snapshot<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<EngineSnapshot, InvalidSnapshotError> {
    serde_path_to_error::deserialize(input)
        .map_err(|error| InvalidSnapshotError::NotUsable(error.to_string()))
}

/// why: node ids are positions in the graph built from the railway, so a
/// snapshot taken on another railway would point at the wrong track. A damaged
/// one can also hold what no session does, and would stop or hang the engine.
pub fn check_snapshot_fits(
    graph: &RailGraph,
    snapshot: &EngineSnapshot,
) -> Result<(), InvalidSnapshotError> {
    let state = &snapshot.state;
    let nodes = graph.nodes.0.len();
    let fits = state.lies.0.len() == nodes
        && state.aspects.0.len() == nodes
        && state.crossings.len() == graph.crossings.len()
        && segs_of(state).all(|s| s.node.index() < nodes)
        && state.departures.iter().all(|d| d.exit.index() < nodes)
        && state.failures.iter().all(|failure| {
            let node = graph.nodes.0.get(failure.node.index());
            node.and_then(failure_kind).is_some()
        })
        && nodes_of(state).all(|node| node.index() < nodes);
    if !fits {
        return Err(InvalidSnapshotError::DifferentRailway);
    }
    check_numbers(snapshot)
        .and_then(|()| check_trains(graph, state))
        .and_then(|()| check_routes(graph, state))
        .map_err(|reason| InvalidSnapshotError::NotUsable(reason.to_owned()))
}

/// why: far past any session, and near enough that the clock still moves by a step.
const MOST_TIME: f64 = 1e12;
/// why: far past any train, and small enough that the track a step covers can be walked.
const MOST_SPEED_MS: f64 = 1e4;
/// why: the engine looks ahead as far as a train needs to stop, which on a ring of track goes round and round.
const MOST_BRAKING_M: f64 = 1e8;
/// why: room to count on from, in every number that is counted up.
const MOST_COUNT: i64 = 1 << 53;

fn require(holds: bool, otherwise: &'static str) -> Result<(), &'static str> {
    if holds { Ok(()) } else { Err(otherwise) }
}

fn within(value: f64, least: f64, most: f64) -> bool {
    value >= least && value <= most
}

fn is_time(time: f64) -> bool {
    within(time, -MOST_TIME, MOST_TIME)
}

fn is_count(count: i64) -> bool {
    (0..MOST_COUNT).contains(&count)
}

fn check_numbers(snapshot: &EngineSnapshot) -> Result<(), &'static str> {
    let state = &snapshot.state;
    // why: a step is taken once a whole one is owed, give or take rounding, so a hair below nothing is left.
    require(
        within(state.carry, -SIM_DT, 1.0),
        "The clock is part way through more than a step.",
    )?;
    require(
        clock_speed_log_text(state.speed).is_some(),
        "The clock speed is not one there is.",
    )?;
    let crossings = state.crossings.iter();
    let departures = state.departures.iter();
    let failures = state.failures.iter();
    let times = crossings
        .flat_map(|c| [c.change_at, c.down_since])
        .chain(departures.flat_map(|d| d.clears_at))
        .chain(failures.flat_map(|f| [f.failed_at, f.repair_at]))
        .chain(state.pending.iter().map(|p| p.commit_at))
        .chain(state.locked_routes.iter().map(|lock| lock.release_at))
        .chain(state.last_delay_at)
        .chain([state.time, state.track_checked_at])
        .chain(snapshot.log.iter().map(|line| line.time));
    require(times.into_iter().all(is_time), "A time is not a time.")?;
    require(
        within(state.train_failure_hours, 0.0, MOST_TIME) && snapshot.max_lateness.mins.is_finite(),
        "A number is not a number.",
    )?;
    let c = &state.counters;
    let counters = [
        c.on_time_arrivals,
        c.late_arrivals,
        c.early_arrivals,
        c.tot_late_arr_mins,
        c.tot_early_arr_mins,
        c.on_time_passes,
        c.late_passes,
        c.early_passes,
        c.tot_late_pass_mins,
        c.tot_early_pass_mins,
        c.on_time_deps,
        c.late_deps,
        c.tot_late_dep_mins,
        c.on_time_exits,
        c.late_exits,
        c.early_exits,
        c.tot_late_exit_mins,
        c.tot_early_exit_mins,
        c.missed_stops,
        c.other_missed_events,
        c.skipped_events,
        c.unexpected_exits,
        c.incorrect_exits,
        c.spads,
        c.spad_risks,
        c.derailments,
        c.crashed_trains,
        c.excess_lc_down_mins,
        c.random_delay_mins,
        c.train_failures,
    ];
    require(
        counters.iter().all(|count| count.is_finite()),
        "A count is not a number.",
    )?;
    let numbered = [state.next_route_id, state.next_message_id];
    let repeats = state.runs.iter().map(|run| run.repeat);
    require(
        numbered.into_iter().chain(repeats).all(is_count),
        "A count is out of range.",
    )
}

/// Whether the second segment is where the track leads from the first.
fn follows(graph: &RailGraph, from: Seg, to: Seg) -> bool {
    let step = Step {
        node: to.node,
        entry: to.entry,
    };
    step_from(graph, from.node, from.exit) == Some(step)
}

/// Whether these are paths of their nodes, each leading to the next.
fn is_track(graph: &RailGraph, segs: &[Seg]) -> bool {
    let next = segs.iter().skip(1);
    segs.iter().all(|&seg| path_of(graph, seg).is_some())
        && segs.iter().zip(next).all(|(&a, &b)| follows(graph, a, b))
}

fn check_train(graph: &RailGraph, state: &SimState, train: &Train) -> Result<(), &'static str> {
    let Some(&front) = train.segs.last() else {
        return Err("A train is on no track.");
    };
    require(
        is_track(graph, &train.segs),
        "A train is on track that does not join up.",
    )?;
    let order = match train.control {
        TrainControl::Signaller {
            order: SignallerOrder::Step { remaining_m },
            ..
        } => remaining_m,
        TrainControl::Signaller { .. } | TrainControl::Timetable => 0.0,
    };
    let working = &train.working;
    let times = [working.arrived_at, working.release_at];
    let numbers = [train.power_w, train.delay_s, order];
    require(
        numbers.iter().all(|n| n.is_finite())
            && within(train.length_m, 0.0, MOST_BRAKING_M)
            && within(train.mass_kg, f64::MIN_POSITIVE, f64::MAX)
            && within(train.brake_rate, f64::MIN_POSITIVE, f64::MAX)
            && within(train.speed, 0.0, MOST_SPEED_MS)
            && within(train.max_speed, 0.0, MOST_SPEED_MS)
            && train
                .signaller_max_speed
                .is_none_or(|cap| within(cap, 0.0, MOST_SPEED_MS))
            && times.into_iter().flatten().all(is_time)
            && is_time(working.last_action_at)
            && working.extra_dwell.is_finite(),
        "A train has a number that no train has.",
    )?;
    let fastest = train.speed.max(train.max_speed);
    require(
        fastest * fastest / train.brake_rate <= MOST_BRAKING_M,
        "A train could never stop.",
    )?;
    // why: a front further on than this would be walked there one cell at a time. A train turned
    // round just after joining has its front behind the cell, and one leaving at an exit runs past it.
    let ahead = 4.0 * seg_length(graph, front) + 1.0;
    require(
        within(train.front_m, -MOST_BRAKING_M, ahead),
        "A train is past the end of its track.",
    )?;
    let reminded = train.action_reminders.iter().map(|r| r.index);
    require(
        is_count(working.repeat)
            && std::iter::once(working.index)
                .chain(reminded)
                .all(|index| i64::try_from(index).is_ok_and(is_count)),
        "A train's working is out of range.",
    )?;
    require(
        is_count(train.id.0) && train.id.0 < state.next_train_id,
        "A train has a number that has not been given out.",
    )
}

fn check_trains(graph: &RailGraph, state: &SimState) -> Result<(), &'static str> {
    require(is_count(state.next_train_id), "A count is out of range.")?;
    let mut ids = IndexSet::new();
    for train in &state.trains {
        require(ids.insert(train.id), "Two trains have the same number.")?;
        check_train(graph, state, train)?;
    }
    let aspects = state.aspects.0.iter();
    let lies = state.lies.0.iter();
    let pending = state.pending.iter().flat_map(|p| &p.lies);
    require(
        aspects.into_iter().all(|aspect| (0..=3).contains(aspect))
            && lies
                .chain(pending.map(|(_, rail)| rail))
                .all(|rail| (-1..=1).contains(&rail.0)),
        "A signal or a set of points is in no position there is.",
    )
}

fn check_routes(graph: &RailGraph, state: &SimState) -> Result<(), &'static str> {
    let pending = state.pending.iter().map(|pending| &pending.route);
    let set = state.routes.iter().chain(pending);
    let locked = state.locked_routes.iter().map(|lock| &lock.route);
    let mut held = IndexSet::new();
    for route in set.clone().chain(locked) {
        require(
            is_track(graph, &route.segs),
            "A route is over track that does not join up.",
        )?;
        require(
            route.segs.iter().all(|&seg| held.insert(seg)),
            "Two routes are set over the same track.",
        )?;
    }
    // why: two routes would each work the signal out for itself, and might never agree.
    let mut signals = IndexSet::new();
    let facing = set
        .flat_map(|route| &route.segs)
        .filter(|&&seg| is_facing_signal(graph, seg));
    for seg in facing {
        require(signals.insert(seg.node), "Two routes work the same signal.")?;
    }
    Ok(())
}

/// The nodes named on their own, not as part of a segment.
fn nodes_of(state: &SimState) -> impl Iterator<Item = NodeId> {
    let pending = state.pending.iter().flat_map(|pending| &pending.lies);
    let allowed = state.trains.iter().flat_map(|train| {
        let red = match &train.control {
            TrainControl::Signaller {
                allowed_red_signal_node,
                ..
            } => *allowed_red_signal_node,
            TrainControl::Timetable => None,
        };
        [train.allowed_call_on_node, red]
    });
    let signals = state.calling_on_signals.iter().copied();
    signals
        .chain(pending.map(|&(node, _)| node))
        .chain(allowed.flatten())
}

fn segs_of(state: &SimState) -> impl Iterator<Item = &Seg> {
    let routes = state.routes.iter();
    let pending = state.pending.iter().map(|pending| &pending.route);
    let locked = state.locked_routes.iter().map(|locked| &locked.route);
    routes
        .chain(pending)
        .chain(locked)
        .flat_map(|route| &route.segs)
        .chain(state.trains.iter().flat_map(|train| &train.segs))
}

/// why: a copy, so the saved snapshot cannot change under the engine that was built from it.
pub fn take_snapshot(
    state: &SimState,
    log: &[LogLine],
    max_lateness: &MaxLateness,
    log_cut_before: bool,
) -> EngineSnapshot {
    let cut = log.len().saturating_sub(SNAPSHOT_LOG_LIMIT);
    EngineSnapshot {
        state: state.clone(),
        log: log.iter().skip(cut).cloned().collect(),
        max_lateness: max_lateness.clone(),
        log_cut: log_cut_before || cut > 0,
    }
}

#[cfg(test)]
mod tests;
