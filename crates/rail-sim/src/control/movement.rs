//! Turning a stopped train round, and taking it past what is just ahead of it.

use rail_core::numbers;

use super::{NO_POWER, Outcome, Refusal, controllable, forget_stop, front_location, refuse};
use crate::context::RunnerContext;
use crate::graph::{
    RailGraph, Seg, is_facing_signal, leaves_map, occ_key_of, place_name, seg_length,
};
use crate::log::LineMark;
use crate::occupancy::{holder_of, next_seg, train_keys};
use crate::timetable::{merge_train_into, reverse};
use crate::trains::has_power;
use crate::types::{
    CommandResult, SignallerOrder, SimState, Train, TrainControl, TrainId, TrainStatus, WaitReason,
};

const NOT_ON_RAILWAY: &str = "Train is not on the railway.";

/// Has the signaller's train stand where it is, with no red signal it may pass.
fn hold_still(train: &mut Train) {
    if let TrainControl::Signaller {
        order,
        allowed_red_signal_node,
        ..
    } = &mut train.control
    {
        *order = SignallerOrder::Stop;
        *allowed_red_signal_node = None;
    }
    train.status = TrainStatus::Waiting;
    train.wait = Some(WaitReason::Signaller);
}

pub(super) fn change_direction(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let train = controllable(ctx.state, id, "change direction")?;
    if train.control == TrainControl::Timetable {
        return refuse("Take signaller control before changing direction.");
    }
    if train.speed > 0.0 {
        return refuse("Train must be stopped before changing direction.");
    }
    if train.segs.is_empty() {
        return refuse(NOT_ON_RAILWAY);
    }
    if train.segs.len() == 1 && train.front_m <= 0.0 {
        return refuse("Train has not entered the railway yet.");
    }

    reverse(ctx, id);
    let train = &mut ctx.state.trains[id];
    hold_still(train);
    if train.working.at.is_some() && train.working.at.as_deref() != front_location(ctx.graph, train)
    {
        forget_stop(train);
    }

    let line = format!("{} changed direction", train.headcode);
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

fn step_distance_ahead(
    graph: &RailGraph,
    state: &SimState,
    train: &Train,
    front: Seg,
    front_len: f64,
    rem: f64,
) -> Result<f64, Refusal> {
    let Some(next) = next_seg(graph, &state.lies, front) else {
        return if leaves_map(graph, front) {
            Ok(front_len)
        } else {
            refuse("Train is at buffer stops.")
        };
    };
    let allowed_red = match train.control {
        TrainControl::Signaller {
            allowed_red_signal_node,
            ..
        } => allowed_red_signal_node,
        TrainControl::Timetable => None,
    };
    if is_facing_signal(graph, next)
        && state.aspects[next.node] == 0
        && Some(next.node) != allowed_red
    {
        return refuse("Cannot step forward past a red signal.");
    }
    let others = train_keys(graph, state.trains.iter().filter(|t| t.id != train.id));
    if holder_of(graph, &others, next).is_some() {
        return refuse("Track ahead is occupied by another train.");
    }
    Ok(rem + seg_length(graph, next))
}

pub(super) fn step_forward(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let graph = ctx.graph;
    let train = &*controllable(ctx.state, id, "step forward")?;
    if train.control == TrainControl::Timetable {
        return refuse("Take signaller control before stepping forward.");
    }
    if train.speed > 0.0 {
        return refuse("Train must be stopped before stepping forward.");
    }
    if !has_power(train) {
        return refuse(NO_POWER);
    }
    let Some(&front) = train.segs.last() else {
        return refuse(NOT_ON_RAILWAY);
    };

    let front_len = seg_length(graph, front);
    let rem = numbers::max(0.0, front_len - train.front_m);
    let remaining_m = if rem <= 0.05 {
        let state = &*ctx.state;
        step_distance_ahead(graph, state, &state.trains[id], front, front_len, rem)?
    } else {
        rem
    };

    let train = &mut ctx.state.trains[id];
    if let TrainControl::Signaller { order, .. } = &mut train.control {
        *order = SignallerOrder::Step { remaining_m };
    }
    train.status = TrainStatus::Waiting;
    train.wait = None;
    let line = format!("{} ordered to step forward", train.headcode);
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

pub(super) fn pass_red(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let graph = ctx.graph;
    let train = &*controllable(ctx.state, id, "move")?;
    if train.control == TrainControl::Timetable {
        return refuse("Take signaller control before passing a red signal.");
    }
    if train.speed > 0.0 {
        return refuse("Train must be stopped before passing a red signal.");
    }
    if !has_power(train) {
        return refuse(NO_POWER);
    }

    let state = &mut *ctx.state;
    let red = seg_just_ahead(graph, state, &state.trains[id])
        .filter(|&next| is_facing_signal(graph, next) && state.aspects[next.node] == 0);
    let Some(next) = red else {
        return refuse("Train is not stopped at a red signal.");
    };

    let train = &mut state.trains[id];
    if let TrainControl::Signaller {
        order,
        allowed_red_signal_node,
        ..
    } = &mut train.control
    {
        *allowed_red_signal_node = Some(next.node);
        *order = SignallerOrder::Move;
    }
    train.status = TrainStatus::Waiting;
    train.wait = None;
    let line = format!(
        "{} authorised to pass red signal at {}",
        train.headcode,
        place_name(&graph[next.node])
    );
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

/// why: a front more than a metre short of the cell end has not reached the joint yet.
const AT_JOINT_M: f64 = 1.0;

fn seg_just_ahead(graph: &RailGraph, state: &SimState, train: &Train) -> Option<Seg> {
    let front = *train.segs.last()?;
    let rem = f64::max(0.0, seg_length(graph, front) - train.front_m);
    if rem > AT_JOINT_M {
        None
    } else {
        next_seg(graph, &state.lies, front)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meets {
    Front,
    Rear,
}

/// why: a front facing back along `next` has to turn round before it can join.
/// A rear already on `next` can be coupled to directly.
fn join_orientation(other: &Train, next: Seg) -> Option<Meets> {
    let facing_back = Seg {
        node: next.node,
        entry: next.exit,
        exit: next.entry,
    };
    if other.segs.last() == Some(&facing_back) {
        Some(Meets::Front)
    } else if other.segs.first() == Some(&next) {
        Some(Meets::Rear)
    } else {
        None
    }
}

/// The train one stands up against, and the track where they meet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainAhead<'a> {
    pub other: &'a Train,
    pub next: Seg,
}

/// why: the menu offers a join from the same check that carries it out.
pub fn train_just_ahead<'a>(
    graph: &RailGraph,
    state: &'a SimState,
    train: &Train,
) -> Option<TrainAhead<'a>> {
    let next = seg_just_ahead(graph, state, train)?;
    let next_key = occ_key_of(graph, next);
    let holds = |other: &Train| other.segs.iter().any(|&s| occ_key_of(graph, s) == next_key);
    let mut trains = state.trains.iter();
    let other = trains.find(|t| t.id != train.id && holds(t))?;
    Some(TrainAhead { other, next })
}

pub(super) fn signaller_join(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let graph = ctx.graph;
    controllable(ctx.state, id, "join another train")?;
    let train = &ctx.state.trains[id];
    if train.control == TrainControl::Timetable {
        return refuse("Take signaller control before joining trains.");
    }
    if train.speed > 0.0 {
        return refuse("Train must be stopped before joining.");
    }
    let Some(&front) = train.segs.last() else {
        return refuse(NOT_ON_RAILWAY);
    };

    let Some(TrainAhead { other, next }) = train_just_ahead(graph, ctx.state, train) else {
        return refuse("There is no train immediately ahead to join.");
    };
    match other.status {
        TrainStatus::Crashed => return refuse("Cannot join to a crashed train."),
        TrainStatus::Derailed => return refuse("Cannot join to a derailed train."),
        TrainStatus::Running
        | TrainStatus::Dwelling
        | TrainStatus::Waiting
        | TrainStatus::Spad
        | TrainStatus::Finished => {}
    }
    if other.speed > 0.0 {
        return refuse("The train ahead must be stopped before joining.");
    }
    if other.control == TrainControl::Timetable {
        return refuse("The train ahead must be under signaller control before joining.");
    }
    let Some(meets) = join_orientation(other, next) else {
        return refuse("Cannot join trains at this track configuration.");
    };

    let other = other.id;
    if meets == Meets::Front {
        reverse(ctx, other);
    }

    let old_front_len = seg_length(graph, front);
    let train = &mut ctx.state.trains[id];
    if train.front_m < old_front_len {
        train.front_m = old_front_len;
    }
    let rear_segs = train.segs.clone();
    ctx.state.trains[other].segs.splice(0..0, rear_segs);
    merge_train_into(ctx, other, id);
    hold_still(&mut ctx.state.trains[other]);

    let trains = &ctx.state.trains;
    let line = format!(
        "{} joined to {}",
        trains[id].headcode, trains[other].headcode
    );
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}
