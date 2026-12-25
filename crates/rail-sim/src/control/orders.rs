//! Taking a train over, giving it back, and telling it to go or stop.

use super::{NO_POWER, NOT_FOUND, Outcome, Refusal, controllable, forget_stop, front_location};
use super::{refuse, wreck_refusal};
use crate::calling_on::end_calling_on;
use crate::context::RunnerContext;
use crate::graph::RailGraph;
use crate::log::LineMark;
use crate::timetable::on_stopped;
use crate::train_failures::failure_place;
use crate::trains::{has_power, is_wrecked};
use crate::types::{
    CommandResult, RunStatus, SignallerOrder, Train, TrainControl, TrainId, TrainStatus, WaitReason,
};

/// why: a signal, a train, buffers or no power still blocks a train the signaller is driving. A station wait does not.
const fn is_obstruction(wait: Option<WaitReason>) -> bool {
    match wait {
        Some(WaitReason::Signal | WaitReason::Train | WaitReason::Buffers | WaitReason::Power) => {
            true
        }
        Some(WaitReason::Station | WaitReason::Signaller) | None => false,
    }
}

pub fn can_restore_timetable(graph: &RailGraph, train: &Train) -> Result<(), Refusal> {
    if let Some(wrecked) = wreck_refusal(train, "be controlled") {
        return Err(wrecked);
    }
    let TrainControl::Signaller {
        restore_location, ..
    } = &train.control
    else {
        return refuse("Train is already under timetable control.");
    };
    if train.speed > 0.0 {
        return refuse("Train must be stopped before restoring timetable control.");
    }
    if train.working.done {
        return refuse("Train has finished its timetable.");
    }
    match restore_location {
        Some(place) if front_location(graph, train) != Some(place) => refuse(format!(
            "Return train to {place} before restoring timetable control."
        )),
        _ => Ok(()),
    }
}

pub(super) fn take_control(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let train = controllable(ctx.state, id, "be controlled")?;
    if matches!(train.control, TrainControl::Signaller { .. }) {
        return refuse("Train is already under signaller control.");
    }

    end_calling_on(ctx.state, id);
    let train = &mut ctx.state.trains[id];
    if train.speed > 0.0 {
        train.control = TrainControl::Signaller {
            order: SignallerOrder::Move,
            restore_location: None,
            allowed_red_signal_node: None,
        };
        train.status = TrainStatus::Running;
        train.wait = None;
    } else {
        train.control = TrainControl::Signaller {
            order: SignallerOrder::Stop,
            restore_location: train.working.at.clone(),
            allowed_red_signal_node: None,
        };
        train.speed = 0.0;
        let keep_wait = train.status == TrainStatus::Waiting && is_obstruction(train.wait);
        train.status = TrainStatus::Waiting;
        if !keep_wait {
            train.wait = Some(WaitReason::Signaller);
        }
    }
    let line = format!("{} placed under signaller control", train.headcode);
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

pub(super) fn restore_timetable(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let graph = ctx.graph;
    let Some(train) = ctx.state.trains.find_mut(id) else {
        return refuse(NOT_FOUND);
    };
    can_restore_timetable(graph, train)?;

    let restore_location = match std::mem::replace(&mut train.control, TrainControl::Timetable) {
        TrainControl::Signaller {
            restore_location, ..
        } => restore_location,
        TrainControl::Timetable => None,
    };
    let line = format!("{} restored to timetable control", train.headcode);
    ctx.info(line, LineMark::None);

    let now = ctx.state.time;
    let train = &mut ctx.state.trains[id];
    let here = front_location(graph, train);
    if restore_location.is_some() && here == restore_location.as_deref() {
        train.working.at = restore_location;
        train.working.arrived_at.get_or_insert(now);
    } else if train.working.at.is_some() && train.working.at.as_deref() != here {
        forget_stop(train);
    }

    if train.working.at.is_some() && train.working.at.as_deref() == here {
        train.status = TrainStatus::Dwelling;
        train.wait = None;
    } else {
        train.status = TrainStatus::Waiting;
        // why: a train already standing sends no "stopped", so one driven into its platform by hand would never arrive.
        let wait = train.wait.take();
        on_stopped(ctx, id, wait);
    }
    Ok(CommandResult::done())
}

pub(super) fn move_forwards(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let train = controllable(ctx.state, id, "be moved")?;
    let powered = has_power(train);
    let TrainControl::Signaller { order, .. } = &mut train.control else {
        return refuse("Take signaller control before ordering movement.");
    };
    if train.speed <= 0.0 && !powered {
        return refuse(NO_POWER);
    }

    *order = SignallerOrder::Move;
    if train.speed <= 0.0 {
        train.status = TrainStatus::Waiting;
        if train.wait == Some(WaitReason::Signaller) {
            train.wait = None;
        }
    }
    let line = format!("{} ordered to move forwards", train.headcode);
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

pub(super) fn stop_train(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let train = controllable(ctx.state, id, "be controlled")?;
    let TrainControl::Signaller { order, .. } = &mut train.control else {
        return refuse("Take signaller control before stopping the train.");
    };

    *order = SignallerOrder::Stop;
    if train.speed <= 0.0 {
        train.speed = 0.0;
        train.status = TrainStatus::Waiting;
        if matches!(train.wait, None | Some(WaitReason::Station)) {
            train.wait = Some(WaitReason::Signaller);
        }
    }
    let line = format!("{} ordered to stop", train.headcode);
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

pub(super) fn repair_train(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let train = controllable(ctx.state, id, "be repaired")?;
    if !train.failed {
        return refuse("The train has not failed.");
    }
    let TrainControl::Signaller { order, .. } = &mut train.control else {
        return refuse("Take signaller control before repairing the train.");
    };
    if train.speed > 0.0 {
        return refuse("Train must be stopped before it can be repaired.");
    }

    train.failed = false;
    train.join_refused = false;
    // why: an order given before the failure must not send it off again by itself.
    *order = SignallerOrder::Stop;
    train.status = TrainStatus::Waiting;
    train.wait = Some(WaitReason::Signaller);
    // why: a second failure at the same stop is worth a second line.
    train.working.held_reported = false;
    let place = failure_place(ctx.graph, train);
    let line = format!("{} failure repaired at {place}", train.headcode);
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

pub(super) fn remove_train(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let Some(train) = ctx.state.trains.find(id) else {
        return refuse(NOT_FOUND);
    };
    if !is_wrecked(train) {
        if train.control == TrainControl::Timetable {
            return refuse("Take signaller control before removing a train.");
        }
        if train.speed > 0.0 {
            return refuse("Train must be stopped before removing it from the railway.");
        }
    }

    let line = format!("{} removed from railway by signaller", train.headcode);
    ctx.state.trains.remove(id);
    let mut runs = ctx.state.runs.iter_mut();
    if let Some(run) = runs.find(|run| run.train_id == Some(id)) {
        run.status = RunStatus::Done;
    }
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}
