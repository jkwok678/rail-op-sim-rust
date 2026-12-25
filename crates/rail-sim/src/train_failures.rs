//! Trains that lose their power.

use rail_core::track::TrackKind;

use crate::calling_on::end_calling_on;
use crate::context::RunnerContext;
use crate::graph::{RailGraph, place_name};
use crate::messages::{Announcement, announce};
use crate::random::random_below;
use crate::trains::{has_power, is_wrecked};
use crate::types::{CommandResult, LogLevel, RunState, Train, TrainControl, TrainId};

const MAX_HOURS: f64 = 9999.0;

/// why: a name anywhere under the train says more than a cell reference, and the front's is the nearer one.
pub fn failure_place(graph: &RailGraph, train: &Train) -> String {
    let mut nodes = train.segs.iter().rev().map(|seg| &graph[seg.node]);
    let Some(front) = nodes.clone().next() else {
        return "the railway".to_owned();
    };
    place_name(nodes.find(|node| node.location.is_some()).unwrap_or(front))
}

/// why: RailOS spares a train that is part way on or off the railway, or that the signaller is holding still.
fn can_fail(graph: &RailGraph, train: &Train) -> bool {
    if !has_power(train) || is_wrecked(train) {
        return false;
    }
    let at_rest = match train.control {
        TrainControl::Signaller { .. } => train.speed <= 0.0,
        TrainControl::Timetable => train.working.done,
    };
    !at_rest
        && train
            .segs
            .iter()
            .all(|seg| graph[seg.node].kind != TrackKind::Exit)
}

fn fail(ctx: &mut RunnerContext<'_>, train: TrainId) {
    let state = &mut *ctx.state;
    state.trains[train].failed = true;
    end_calling_on(state, train);
    state.counters.train_failures += 1.0;
    let failed = &state.trains[train];
    let headcode = &failed.headcode;
    let what = format!(
        "suffered an onboard power failure at {}",
        failure_place(ctx.graph, failed)
    );
    let announcement = Announcement {
        level: LogLevel::Warning,
        text: format!("{headcode} {what}"),
        screen: None,
        message: Some(format!("{headcode} has {what}")),
    };
    announce(state, ctx.log, announcement);
}

pub fn fail_trains(ctx: &mut RunnerContext<'_>) {
    if ctx.state.train_failure_hours <= 0.0 {
        return;
    }
    let steps = ctx.state.train_failure_hours * ctx.chances.train_failure_steps_per_hour;
    for train in ctx.state.trains.ids() {
        if can_fail(ctx.graph, &ctx.state.trains[train])
            && random_below(&mut ctx.state.random, steps) == 0.0
        {
            fail(ctx, train);
        }
    }
}

pub fn set_train_failure_rate(ctx: &mut RunnerContext<'_>, hours: f64) -> CommandResult {
    if ctx.state.run != RunState::Prestart {
        return CommandResult::refused("Train failures can only be set before the clock starts.");
    }
    // why: a fraction, and a number with no end, both leave something other than zero here.
    if hours.fract() != 0.0 || !(0.0..=MAX_HOURS).contains(&hours) {
        return CommandResult::refused(format!(
            "The hours must be a whole number from 0 to {MAX_HOURS}."
        ));
    }
    ctx.state.train_failure_hours = hours;
    CommandResult::done()
}

#[cfg(test)]
mod tests;
