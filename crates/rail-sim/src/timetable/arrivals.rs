//! What a train did as it ran: arrivals, passes, exits, and what it missed.

use rail_core::timetable::{Action, SimTime, Stop, action_location};

use super::joins::dwell_for_join;
use super::places::standing_at;
use super::working::{actions_of, offset_of, stop_target};
use crate::context::RunnerContext;
use crate::graph::{Seg, place_name};
use crate::log::TimedKind;
use crate::reminders::mark_of;
use crate::types::{RunStatus, TrainControl, TrainId, TrainStatus, TrainWorking, WaitReason};

/// why: `None` when that kind is not a counted miss, so it is neither logged nor numbered.
const fn missed_phrase(action: &Action) -> Option<&'static str> {
    match action {
        Action::Pass(_) => Some("missed passing"),
        Action::FrontSplit(_) | Action::RearSplit(_) => Some("failed to split at"),
        Action::JoinedBy(_) => Some("failed to be joined by another train at"),
        Action::FinishJoin(_) => Some("failed to join another train at"),
        Action::FinishNewService(_)
        | Action::FinishToShuttle(_)
        | Action::FinishShuttleRemainHere(_)
        | Action::FinishShuttleNewService(_) => Some("failed to form a new service at"),
        Action::FinishRemainHere(_) => Some("failed to terminate at"),
        Action::Stop(_)
        | Action::StartNew(_)
        | Action::StartFromSplit(_)
        | Action::StartNewService(_)
        | Action::StartNewShuttle(_)
        | Action::StartShuttle(_)
        | Action::StartFromShuttle(_)
        | Action::ChangeDirection(_)
        | Action::ChangeDescription(_)
        | Action::ChangeMaxSpeed(_)
        | Action::FinishExit(_) => None,
    }
}

/// Counts and logs each action from the train's next one up to `to`.
fn miss_until(ctx: &mut RunnerContext<'_>, id: TrainId, to: usize) {
    let services = ctx.services;
    let state = &mut *ctx.state;
    let train = &state.trains[id];
    let w = &train.working;
    for action in actions_of(services, w).iter().take(to).skip(w.index) {
        let headcode = &train.headcode;
        if let Action::Stop(stop) = action {
            state.counters.missed_stops += 1.0;
            let text = format!("{headcode} missed its stop at {}", stop.location);
            ctx.log.error(state.time, text);
            continue;
        }
        let Some(phrase) = missed_phrase(action) else {
            continue;
        };
        let place = match action_location(action) {
            Some(location) => location.to_owned(),
            None => standing_at(ctx.graph, train),
        };
        state.counters.other_missed_events += 1.0;
        let text = format!("{headcode} {phrase} {place}");
        ctx.log.error(state.time, text);
    }
}

/// why: `None` when something other than a stop or pass comes first, so a later
/// booking of the same name is not this call.
fn find_booking(actions: &[Action], from: usize, location: &str) -> Option<usize> {
    for (index, action) in actions.iter().enumerate().skip(from) {
        if action_location(action)? == location {
            return Some(index);
        }
    }
    None
}

/// why: a train held at a signal or behind another, short of the platform's end, has still arrived.
pub fn on_stopped(ctx: &mut RunnerContext<'_>, id: TrainId, reason: Option<WaitReason>) {
    let graph = ctx.graph;
    let train = &ctx.state.trains[id];
    let target = stop_target(ctx, train).filter(|target| !target.is_empty());
    let front = train.segs.last();
    let here = front.and_then(|seg| graph[seg.node].location.as_deref());
    let arrives = matches!(
        reason,
        Some(WaitReason::Station | WaitReason::Signal | WaitReason::Train)
    );
    if let Some(target) = target
        && here == Some(target)
        && arrives
    {
        on_station_stop(ctx, id, target);
    }
    dwell_for_join(ctx, id);
}

pub fn on_enter_location(ctx: &mut RunnerContext<'_>, id: TrainId, location: &str) {
    let services = ctx.services;
    let train = &ctx.state.trains[id];
    let w = &train.working;
    if w.done || matches!(train.control, TrainControl::Signaller { .. }) {
        return;
    }
    let actions = actions_of(services, w);
    let Some(index) = find_booking(actions, w.index, location) else {
        return;
    };
    miss_until(ctx, id, index);
    let now = ctx.state.time;
    let train = &mut ctx.state.trains[id];
    train.working.index = index;
    let Some(Action::Pass(pass)) = actions.get(index) else {
        return;
    };
    let booked = pass.time + offset_of(services, &train.working);
    let mark = mark_of(train, pass.warning == Some(true), false);
    let text = format!("{} passed {location}", train.headcode);
    train.working.index += 1;
    train.working.last_action_at = now;
    ctx.timed(booked, text, TimedKind::Pass, mark);
}

fn on_station_stop(ctx: &mut RunnerContext<'_>, id: TrainId, location: &str) {
    let services = ctx.services;
    let now = ctx.state.time;
    let train = &mut ctx.state.trains[id];
    let w = &train.working;
    let Some(Action::Stop(stop)) = actions_of(services, w).get(w.index) else {
        return;
    };
    if stop.location != location {
        return;
    }
    let booked = stop.arrive.or(stop.depart).unwrap_or(0.0) + offset_of(services, w);
    let mark = mark_of(train, stop.warning == Some(true), false);
    let text = format!("{} arrived at {location}", train.headcode);
    arrive_at(&mut train.working, stop, now);
    train.status = TrainStatus::Dwelling;
    ctx.timed(booked, text, TimedKind::Arrival, mark);
}

pub fn arrive_at(w: &mut TrainWorking, stop: &Stop, time: SimTime) {
    w.at = Some(stop.location.clone());
    w.arrived_at = Some(time);
    w.last_action_at = time;
    w.release_at = None;
    // why: a stop with one time is an arrival only. With both, the departure is still to come.
    if stop.arrive.is_none() || stop.depart.is_none() {
        w.index += 1;
    }
}

pub fn on_left_railway(ctx: &mut RunnerContext<'_>, id: TrainId, seg: Seg) {
    let node = &ctx.graph[seg.node];
    let services = ctx.services;
    let state = &mut *ctx.state;
    let w = &state.trains[id].working;
    let done = w.done;
    let actions = actions_of(services, w);
    let finish =
        actions
            .iter()
            .enumerate()
            .skip(w.index)
            .find_map(|(index, action)| match action {
                Action::FinishExit(finish) => Some((index, finish)),
                _ => None,
            });
    if let Some(run) = state.runs.iter_mut().find(|r| r.train_id == Some(id)) {
        run.status = RunStatus::Done;
    }
    if done {
        return;
    }
    let Some((index, finish)) = finish else {
        miss_until(ctx, id, actions.len());
        ctx.state.counters.unexpected_exits += 1.0;
        let text = format!(
            "{} left the railway unexpectedly at {}",
            ctx.state.trains[id].headcode,
            place_name(node)
        );
        ctx.log.error(ctx.state.time, text);
        return;
    };
    miss_until(ctx, id, index);
    if !finish.exits.contains(&node.cell) {
        ctx.state.counters.incorrect_exits += 1.0;
        let text = format!(
            "{} left the railway at the wrong exit, {}",
            ctx.state.trains[id].headcode,
            place_name(node)
        );
        ctx.log.error(ctx.state.time, text);
        return;
    }
    let train = &mut ctx.state.trains[id];
    let booked = finish.time + offset_of(services, &train.working);
    // why: the reminder is on the exit, which the train may have skipped actions to reach.
    let next = std::mem::replace(&mut train.working.index, index);
    let mark = mark_of(train, finish.warning == Some(true), false);
    train.working.index = next;
    let text = format!("{} left railway at {}", train.headcode, place_name(node));
    ctx.timed(booked, text, TimedKind::Exit, mark);
}

#[cfg(test)]
mod tests;
