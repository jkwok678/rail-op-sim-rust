//! What a standing train does next, and when it may leave.

use rail_core::numbers;
use rail_core::timetable::{Action, SimTime, Stop};

use super::commands::{hold_unsupported, remain_here, run_command};
use super::joins::{await_join, joined_by};
use super::places::standing_at;
use super::shuttles::run_shuttle_finish;
use super::splits::{SplitSide, split_train};
use super::working::{MIN_ACTION_GAP, actions_of, first_report, is_command, offset_of};
use crate::context::{Reader, RunnerContext};
use crate::delays::{BookedStop, count_delay, delay_departure};
use crate::log::TimedKind;
use crate::reminders::mark_of;
use crate::service_index::ServiceIndex;
use crate::trains::{has_power, held_behind_train};
use crate::types::{TrainId, TrainStatus, TrainWorking, WaitReason};

/// why: a stop that gives no dwell still holds the train for RailOS's default half minute.
const DEFAULT_DWELL: f64 = 30.0;

const MOST_ACTIONS_AT_ONCE: usize = 16;

pub fn work_dwelling(ctx: &mut RunnerContext<'_>, train: TrainId) {
    for _ in 0..MOST_ACTIONS_AT_ONCE {
        let dwelling = ctx.state.trains[train].status == TrainStatus::Dwelling;
        if !dwelling || !work_one(ctx, train) {
            return;
        }
    }
}

/// Whether the action was done, so the next one may be tried at once.
fn work_one(ctx: &mut RunnerContext<'_>, train: TrainId) -> bool {
    let services = ctx.services;
    let w = &ctx.state.trains[train].working;
    let Some(action) = actions_of(services, w).get(w.index) else {
        return false;
    };
    match action {
        Action::Stop(stop) if Some(&stop.location) == w.at.as_ref() => {
            depart_from_stop(ctx, train, stop);
            false
        }
        Action::Stop(_) | Action::Pass(_) | Action::FinishExit(_) => {
            leave_when_ready(ctx, train);
            false
        }
        Action::FinishRemainHere(_) => {
            remain_here(ctx, train, false);
            false
        }
        Action::ChangeDirection(_)
        | Action::ChangeDescription(_)
        | Action::ChangeMaxSpeed(_)
        | Action::FinishNewService(_) => run_command(ctx, train, action),
        Action::FrontSplit(split) => split_train(ctx, train, split, SplitSide::Front),
        Action::RearSplit(split) => split_train(ctx, train, split, SplitSide::Rear),
        Action::JoinedBy(join) => joined_by(ctx, train, join),
        Action::FinishJoin(join) => {
            await_join(ctx, train, join);
            false
        }
        Action::FinishToShuttle(_)
        | Action::FinishShuttleRemainHere(_)
        | Action::FinishShuttleNewService(_) => run_shuttle_finish(ctx, train, action),
        Action::StartNew(_)
        | Action::StartFromSplit(_)
        | Action::StartNewService(_)
        | Action::StartNewShuttle(_)
        | Action::StartShuttle(_)
        | Action::StartFromShuttle(_) => {
            hold_unsupported(ctx, train, action.kind());
            false
        }
    }
}

fn min_dwell(stop: &Stop) -> f64 {
    stop.min_dwell_seconds.unwrap_or(DEFAULT_DWELL)
}

/// why: the train may not leave before the booked time, the dwell, and the gap since its last action.
fn release_time(w: &TrainWorking, booked: f64, dwell: f64) -> f64 {
    let floor = numbers::max(booked, w.last_action_at + MIN_ACTION_GAP);
    match w.arrived_at {
        Some(arrived_at) => numbers::max(floor, arrived_at + dwell + w.extra_dwell),
        None => floor,
    }
}

fn booked_departure(services: &ServiceIndex, w: &TrainWorking, stop: &Stop) -> SimTime {
    stop.depart.or(stop.arrive).unwrap_or(0.0) + offset_of(services, w)
}

fn stop_release(services: &ServiceIndex, w: &TrainWorking, stop: &Stop) -> SimTime {
    release_time(w, booked_departure(services, w, stop), min_dwell(stop))
}

fn unbooked_release(w: &TrainWorking) -> SimTime {
    release_time(w, f64::NEG_INFINITY, DEFAULT_DWELL)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Departure {
    pub time: SimTime,
    /// The action the train goes on to.
    pub index: usize,
}

/// why: `None` when a train standing at `w.at` has more to do there than leave.
/// RailOS looks past a new description or top speed, which take no time.
pub fn expected_departure(reader: Reader<'_>, w: &TrainWorking) -> Option<Departure> {
    let mut ahead = actions_of(reader.services, w)
        .iter()
        .enumerate()
        .skip(w.index);
    let (index, action) = ahead.find(|(_, action)| {
        !matches!(
            action,
            Action::ChangeDescription(_) | Action::ChangeMaxSpeed(_)
        )
    })?;
    if is_command(action) {
        return None;
    }
    if let Action::Stop(stop) = action
        && Some(&stop.location) == w.at.as_ref()
    {
        let time = w
            .release_at
            .unwrap_or_else(|| stop_release(reader.services, w, stop));
        return Some(Departure {
            time,
            index: index + 1,
        });
    }
    let time = w.release_at.unwrap_or_else(|| unbooked_release(w));
    Some(Departure { time, index })
}

fn delayed_release(ctx: &mut RunnerContext<'_>, train: TrainId, stop: &Stop) -> SimTime {
    let w = &ctx.state.trains[train].working;
    let release_at = stop_release(ctx.services, w, stop);
    if stop.depart.is_none() {
        return release_at;
    }
    let booked = BookedStop {
        location: &stop.location,
        arrived_at: w.arrived_at,
        booked: booked_departure(ctx.services, w, stop),
        dwell: min_dwell(stop) + w.extra_dwell,
        release_at,
    };
    delay_departure(ctx, train, booked)
}

fn depart_from_stop(ctx: &mut RunnerContext<'_>, train: TrainId, stop: &Stop) {
    let w = &ctx.state.trains[train].working;
    let booked = booked_departure(ctx.services, w, stop);
    let release_at = match w.release_at {
        Some(release_at) => release_at,
        None => delayed_release(ctx, train, stop),
    };
    ctx.state.trains[train].working.release_at = Some(release_at);
    if !is_clear_to_leave(ctx, train, release_at) {
        return;
    }
    // why: RailOS warns on a single-time departure only; a stop with both times warns on its arrival.
    let warned = stop.warning == Some(true) && (stop.arrive.is_none() || stop.depart.is_none());
    let leaving = &mut ctx.state.trains[train];
    let mark = mark_of(leaving, warned, true);
    let text = format!("{} departed from {}", leaving.headcode, stop.location);
    ctx.timed(booked, text, TimedKind::Departure, mark);
    count_delay(ctx, train);
    ctx.state.trains[train].working.index += 1;
    set_off(ctx, train);
}

fn leave_when_ready(ctx: &mut RunnerContext<'_>, train: TrainId) {
    let w = &mut ctx.state.trains[train].working;
    let release_at = w.release_at.unwrap_or_else(|| unbooked_release(w));
    w.release_at = Some(release_at);
    if is_clear_to_leave(ctx, train, release_at) {
        set_off(ctx, train);
    }
}

/// why: a train that is due away but cannot move has not departed, so its
/// lateness keeps growing. `wait` is kept up from the moment it arrives,
/// because a train that has stood right ahead of it holds it until the line is
/// clear to the next signal, even if that one leaves first.
fn is_clear_to_leave(ctx: &mut RunnerContext<'_>, train: TrainId, release_at: SimTime) -> bool {
    let behind = held_behind_train(ctx.graph, ctx.state, &ctx.state.trains[train]);
    let standing = &mut ctx.state.trains[train];
    standing.wait = behind.then_some(WaitReason::Train);
    let powered = has_power(standing);
    if ctx.state.time < release_at {
        return false;
    }
    if powered && !behind {
        return true;
    }
    let why = if behind {
        "can't depart because there is a train in front"
    } else {
        "can't depart because it has no power"
    };
    if first_report(ctx, train) {
        let held = &ctx.state.trains[train];
        let text = format!(
            "{} {why} at {}",
            held.headcode,
            standing_at(ctx.graph, held)
        );
        ctx.log.warning_on_screen(ctx.state.time, text);
    }
    false
}

fn set_off(ctx: &mut RunnerContext<'_>, train: TrainId) {
    let time = ctx.state.time;
    let train = &mut ctx.state.trains[train];
    let w = &mut train.working;
    w.at = None;
    w.arrived_at = None;
    w.release_at = None;
    w.extra_dwell = 0.0;
    w.held_reported = false;
    w.last_action_at = time;
    train.status = TrainStatus::Waiting;
    train.wait = None;
}
