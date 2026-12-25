//! What follows from what a train did as it moved.

use crate::context::RunnerContext;
use crate::failures::signal_fails;
use crate::graph::{NodeId, RailGraph, Seg, is_facing_signal, place_name};
use crate::routes::{cancel_fouled_routes, cancel_on_wrong_entry, release_up_to};
use crate::signalling::record_departure;
use crate::timetable::{on_enter_location, on_left_railway, on_stopped};
use crate::trains::{MoveEvent, is_wrecked};
use crate::types::{Train, TrainControl, TrainId, TrainStatus};

fn location_at(graph: &RailGraph, node: NodeId) -> Option<&str> {
    graph[node].location.as_deref()
}

fn entered(ctx: &mut RunnerContext<'_>, id: TrainId, seg: Seg, from: Seg, called_on: bool) {
    let graph = ctx.graph;
    let state = &mut *ctx.state;
    let place = || place_name(&graph[seg.node]);
    if cancel_on_wrong_entry(graph, state, seg, Some(from)).is_some() {
        let text = format!(
            "{} entered a route from the wrong end at {}; the route was cancelled",
            state.trains[id].headcode,
            place()
        );
        ctx.log.error(state.time, text);
    }
    if cancel_fouled_routes(graph, state, seg) {
        let text = format!(
            "{} ran onto track that crosses a route at {}; the route was cancelled",
            state.trains[id].headcode,
            place()
        );
        ctx.log.error(state.time, text);
    }
    release_up_to(state, seg);
    let booked = state.trains[id].control == TrainControl::Timetable && !called_on;
    if booked && is_facing_signal(graph, seg) {
        signal_fails(ctx, seg.node);
    }
    if let Some(location) = location_at(graph, seg.node)
        && location_at(graph, from.node) != Some(location)
    {
        on_enter_location(ctx, id, location);
    }
}

fn halt(train: &mut Train, status: TrainStatus) {
    train.calling_on = false;
    train.status = status;
    train.speed = 0.0;
}

fn crashed(ctx: &mut RunnerContext<'_>, id: TrainId, others: &[TrainId]) {
    let state = &mut *ctx.state;
    halt(&mut state.trains[id], TrainStatus::Crashed);
    for &other in others {
        halt(&mut state.trains[other], TrainStatus::Crashed);
    }
    state.counters.crashed_trains += 1.0 + others.len() as f64;
    for &other in others {
        let text = format!(
            "CRASH: {} collided with {}",
            state.trains[id].headcode, state.trains[other].headcode
        );
        ctx.log.error(state.time, text);
    }
}

#[derive(Debug, Clone, Copy)]
enum Mishap {
    Spad,
    Derailed,
    BufferCrash,
    CrossingCrash,
}

fn mishap(ctx: &mut RunnerContext<'_>, id: TrainId, seg: Seg, what: Mishap) {
    let state = &mut *ctx.state;
    let train = &mut state.trains[id];
    // why: another train may have run into this one earlier in the same step, and nothing after that matters to it.
    if is_wrecked(train) {
        return;
    }
    let counters = &mut state.counters;
    let (status, counter, before, after) = match what {
        Mishap::Spad => (
            TrainStatus::Spad,
            &mut counters.spads,
            "SPAD",
            "PASSED SIGNAL AT DANGER",
        ),
        Mishap::Derailed => (
            TrainStatus::Derailed,
            &mut counters.derailments,
            "DERAILMENT",
            "DERAILED",
        ),
        Mishap::BufferCrash => (
            TrainStatus::Crashed,
            &mut counters.crashed_trains,
            "CRASH",
            "CRASHED INTO BUFFERS",
        ),
        Mishap::CrossingCrash => (
            TrainStatus::Crashed,
            &mut counters.crashed_trains,
            "CRASH",
            "CRASHED INTO ROAD TRAFFIC AT A LEVEL CROSSING",
        ),
    };
    halt(train, status);
    *counter += 1.0;
    let place = place_name(&ctx.graph[seg.node]);
    let text = format!("{before}: {} {after} at {place}", train.headcode);
    ctx.log.error(state.time, text);
}

pub fn handle_move_event(ctx: &mut RunnerContext<'_>, event: &MoveEvent) {
    match *event {
        MoveEvent::Entered {
            train,
            seg,
            from,
            called_on,
        } => entered(ctx, train, seg, from, called_on),
        MoveEvent::Left { train, seg } => {
            let speed = ctx.state.trains[train].speed;
            record_departure(ctx.graph, ctx.state, seg, speed);
            ctx.state.trains.remove(train);
            on_left_railway(ctx, train, seg);
        }
        MoveEvent::Spad { train, seg } => mishap(ctx, train, seg, Mishap::Spad),
        MoveEvent::Crash { train, ref others } => crashed(ctx, train, others),
        MoveEvent::CrossingCrash { train, seg } => mishap(ctx, train, seg, Mishap::CrossingCrash),
        MoveEvent::BufferCrash { train, seg } => mishap(ctx, train, seg, Mishap::BufferCrash),
        MoveEvent::Derailed { train, seg } => mishap(ctx, train, seg, Mishap::Derailed),
        MoveEvent::Stopped { train, reason } => {
            let stopped = &mut ctx.state.trains[train];
            if is_wrecked(stopped) {
                return;
            }
            stopped.calling_on = false;
            on_stopped(ctx, train, reason);
        }
    }
}
