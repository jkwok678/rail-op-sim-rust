//! One step of the clock.

use crate::calling_on::refresh_calling_on_flags;
use crate::clock::SIM_DT;
use crate::context::RunnerContext;
use crate::crossings::work_crossings;
use crate::failures::repair_due;
use crate::route_lock::release_locks;
use crate::routes::{commit_pending_route, drop_single_cells};
use crate::signalling::refresh_aspects_if_changed;
use crate::speed_restrictions::restrict_track;
use crate::timetable::{dispatch_due, stop_target, work_dwelling};
use crate::train_failures::fail_trains;
use crate::trains::move_train;
use crate::types::{TrainControl, TrainStatus};

use super::events::handle_move_event;

fn work_standing_trains(ctx: &mut RunnerContext<'_>) {
    let mut trains = ctx.state.trains.ids();
    ctx.state.trains.watch_added();
    let mut at = 0;
    while let Some(&id) = trains.get(at) {
        let train = &ctx.state.trains[id];
        if train.status == TrainStatus::Dwelling && train.control == TrainControl::Timetable {
            work_dwelling(ctx, id);
            // why: the new part of a split train has its turn in the step it is made.
            trains.extend(ctx.state.trains.take_added());
        }
        at += 1;
    }
}

pub fn step(ctx: &mut RunnerContext<'_>) {
    let graph = ctx.graph;
    ctx.state.time += SIM_DT;
    repair_due(ctx);
    restrict_track(ctx);
    release_locks(ctx.state);
    commit_pending_route(graph, ctx.state);
    drop_single_cells(graph, ctx.state);
    work_crossings(graph, ctx.state, ctx.log);
    dispatch_due(ctx);
    fail_trains(ctx);
    work_standing_trains(ctx);
    refresh_aspects_if_changed(graph, ctx.state, ctx.aspect_inputs);
    let mut events = Vec::new();
    for id in ctx.state.trains.ids() {
        let stop_at = stop_target(ctx, &ctx.state.trains[id]);
        move_train(graph, ctx.state, id, stop_at, SIM_DT, &mut events);
    }
    for event in &events {
        handle_move_event(ctx, event);
    }
    refresh_aspects_if_changed(graph, ctx.state, ctx.aspect_inputs);
    refresh_calling_on_flags(graph, ctx.state, ctx.services);
}
