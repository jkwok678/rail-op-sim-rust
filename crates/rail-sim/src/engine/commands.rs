//! What each command does.

use crate::calling_on::{call_on, refresh_calling_on_flags};
use crate::clock::{
    after_pause, after_run, can_jump_clock, clock_jump_log_text, clock_speed_log_text,
    is_jump_minutes,
};
use crate::context::RunnerContext;
use crate::control::handle_train_command;
use crate::crossings::{toggle_crossing, work_crossings};
use crate::delays::set_delay_mode;
use crate::failures::set_failure_mode;
use crate::log::LineMark;
use crate::route_cancel::cancel_route;
use crate::route_lock::release_locks;
use crate::routes::{check_route_start, set_all_auto_routes, set_route, toggle_points};
use crate::signalling::refresh_aspects_if_changed;
use crate::train_failures::set_train_failure_rate;
use crate::types::{CommandResult, RunState, SimCommand};

fn change_run(ctx: &mut RunnerContext<'_>, next: Option<RunState>, refusal: &str) -> CommandResult {
    let Some(next) = next else {
        return CommandResult::refused(refusal);
    };
    ctx.state.run = next;
    CommandResult::done()
}

fn set_speed(ctx: &mut RunnerContext<'_>, speed: f64) -> CommandResult {
    let Some(text) = clock_speed_log_text(speed) else {
        return CommandResult::refused("That is not a clock speed.");
    };
    if speed != ctx.state.speed {
        ctx.state.speed = speed;
        ctx.info(text, LineMark::None);
    }
    CommandResult::done()
}

fn jump_clock(ctx: &mut RunnerContext<'_>, minutes: f64) -> CommandResult {
    if !is_jump_minutes(minutes) {
        return CommandResult::refused("That is not a clock jump.");
    }
    if !can_jump_clock(ctx.state.run) {
        return CommandResult::refused("The clock can only be moved while paused.");
    }
    let before = ctx.state.time;
    // why: only the time moves. Every stored time is absolute and compared with >=, so each one finishes on the next step and late services come on late, as in RailOS. `carry` is left alone.
    ctx.state.time += minutes * 60.0;
    // why: a lock that came due is released at once, so the saved state never holds one past its time.
    release_locks(ctx.state);
    // why: RailOS stamps the increment log with the pre-jump time (`PauseEntryRestartTime`).
    ctx.log
        .info(before, clock_jump_log_text(minutes), LineMark::None);
    CommandResult::done()
}

fn handle_track_command(ctx: &mut RunnerContext<'_>, command: &SimCommand) -> CommandResult {
    let graph = ctx.graph;
    match *command {
        SimCommand::CheckRouteStart { at, kind } => check_route_start(graph, ctx.state, at, kind),
        SimCommand::SetRoute {
            from,
            to,
            kind,
            ref via,
        } => set_route(ctx, from, to, kind, via),
        SimCommand::SetAllAutoRoutes => set_all_auto_routes(graph, ctx.state),
        SimCommand::CallOn { at } => call_on(graph, ctx.state, ctx.services, at),
        SimCommand::CancelRoute { at, lock } => cancel_route(graph, ctx.state, ctx.log, at, lock),
        SimCommand::TogglePoints { at } => toggle_points(ctx, at),
        SimCommand::ToggleCrossing { at } => toggle_crossing(graph, ctx.state, at),
        SimCommand::SetDelayMode { mode } => set_delay_mode(ctx, mode),
        SimCommand::SetTrainFailureRate { hours } => set_train_failure_rate(ctx, hours),
        _ => CommandResult::refused("Unknown command."),
    }
}

pub fn handle(ctx: &mut RunnerContext<'_>, command: &SimCommand) -> CommandResult {
    match *command {
        SimCommand::Run => {
            let next = after_run(ctx.state.run);
            change_run(ctx, next, "The clock is already running.")
        }
        SimCommand::Pause => {
            let next = after_pause(ctx.state.run);
            change_run(ctx, next, "The clock is not running.")
        }
        SimCommand::SetSpeed { speed } => set_speed(ctx, speed),
        SimCommand::SetFailureMode { mode } => {
            set_failure_mode(ctx, mode);
            CommandResult::done()
        }
        SimCommand::JumpClock { minutes } => jump_clock(ctx, minutes),
        _ => {
            let result = handle_train_command(ctx, command)
                .unwrap_or_else(|| handle_track_command(ctx, command));
            // why: before the clock starts, barriers move at once, so a cancelled route's crossings go straight back up.
            if ctx.state.run == RunState::Prestart {
                work_crossings(ctx.graph, ctx.state, ctx.log);
            }
            refresh_aspects_if_changed(ctx.graph, ctx.state, ctx.aspect_inputs);
            refresh_calling_on_flags(ctx.graph, ctx.state, ctx.services);
            result
        }
    }
}
