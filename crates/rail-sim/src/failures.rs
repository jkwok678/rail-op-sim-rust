//! Points, signals and track that fail, and their repair.
//!
//! why: what has failed is kept apart from the railway itself, whose lies and
//! speeds stay as they are, so a repair has nothing to put back.

use rail_core::timetable::SimTime;
use rail_core::track::TrackKind;

use crate::context::RunnerContext;
use crate::disruptions::{DisruptionLevel, FailureKind, RepairBand};
use crate::graph::{GraphNode, NodeId, RailGraph, place_name};
use crate::log::LineMark;
use crate::messages::{Announcement, announce};
use crate::random::random_below;
use crate::types::{Failure, LogLevel, SimState};

const SHORTEST_REPAIR_MIN: f64 = 10.0;
const REPAIR_SPREAD_MIN: f64 = 170.0;
pub const FAILED_LIMIT_KMH: f64 = 10.0;

/// why: plain track fails by the minute, not each time it is used, so its chance is worked out elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsedKind {
    Points,
    Signal,
}

fn failed_text(kind: FailureKind, at: &str) -> String {
    match kind {
        FailureKind::Points => format!("Points failed at {at}"),
        FailureKind::Signal => format!("Signal failed at {at}"),
        FailureKind::Track => format!("Temporary Speed Restriction at {at}"),
    }
}

fn restored_text(kind: FailureKind, at: &str) -> String {
    match kind {
        FailureKind::Points => format!("Points at {at} restored to full working order"),
        FailureKind::Signal => format!("Signal at {at} restored to full working order"),
        FailureKind::Track => format!(
            "Temporary Speed Restriction at {at} lifted, track restored to full working order"
        ),
    }
}

/// why: the node already says what failed, so the kind is not stored where the two could differ. `None` is track that cannot fail.
pub fn failure_kind(node: &GraphNode) -> Option<FailureKind> {
    match node.kind {
        TrackKind::Switch => Some(FailureKind::Points),
        TrackKind::Signal => Some(FailureKind::Signal),
        // why: RailOS's "simple" track. Signals fail in their own way, and it leaves out the rest.
        TrackKind::Straight | TrackKind::Directed | TrackKind::Curved => Some(FailureKind::Track),
        TrackKind::Linked
        | TrackKind::Exit
        | TrackKind::Buffer
        | TrackKind::BridgeUnderpass
        | TrackKind::Crossover
        | TrackKind::Flyover => None,
    }
}

fn kind_that_failed(node: &GraphNode) -> FailureKind {
    match failure_kind(node) {
        Some(kind) => kind,
        None => unreachable!("Nothing at {} can fail.", place_name(node)),
    }
}

const DIAGNOSIS_S: f64 = 5.0 * 60.0;

/// why: nobody knows how long a repair will take until the fault has been looked at, however short it turns out to be.
pub fn repair_band(failure: &Failure, now: SimTime) -> RepairBand {
    if now - failure.failed_at <= DIAGNOSIS_S {
        return RepairBand::Unknown;
    }
    let minutes_left = (failure.repair_at - now) / 60.0;
    if minutes_left <= 10.0 {
        RepairBand::UnderTenMinutes
    } else if minutes_left <= 30.0 {
        RepairBand::UnderHalfHour
    } else if minutes_left <= 60.0 {
        RepairBand::UnderHour
    } else if minutes_left <= 120.0 {
        RepairBand::UnderTwoHours
    } else {
        RepairBand::OverTwoHours
    }
}

pub fn has_failed(state: &SimState, node: NodeId) -> bool {
    state.failures.iter().any(|f| f.node == node)
}

/// why: a failed signal holds trains by staying red, so the track under it keeps its own speed.
pub fn slows_trains(graph: &RailGraph, state: &SimState, node: NodeId) -> bool {
    has_failed(state, node) && failure_kind(&graph[node]) != Some(FailureKind::Signal)
}

/// why: draws nothing while failures are off, so such a session plays out as it did before there were any.
pub fn fails_now(ctx: &mut RunnerContext<'_>, kind: UsedKind) -> bool {
    let chances = match kind {
        UsedKind::Points => &ctx.chances.points,
        UsedKind::Signal => &ctx.chances.signal,
    };
    match chances.at(ctx.state.failure_mode) {
        Some(one_in) => random_below(&mut ctx.state.random, one_in) == 0.0,
        None => false,
    }
}

/// why: the message box says how it happened, which the log leaves out, so the caller words it.
pub fn record_failure(ctx: &mut RunnerContext<'_>, node: NodeId, message: impl Into<String>) {
    let state = &mut *ctx.state;
    let minutes = random_below(&mut state.random, REPAIR_SPREAD_MIN) + SHORTEST_REPAIR_MIN;
    state.failures.push(Failure {
        node,
        failed_at: state.time,
        repair_at: state.time + minutes * 60.0,
    });
    let at = &ctx.graph[node];
    announce(
        state,
        ctx.log,
        Announcement {
            level: LogLevel::Warning,
            text: failed_text(kind_that_failed(at), &place_name(at)),
            screen: None,
            message: Some(message.into()),
        },
    );
}

/// why: a signal may fail whenever it changes, by a route or under a train. The message, or `None` when it still works.
pub fn signal_fails(ctx: &mut RunnerContext<'_>, node: NodeId) -> Option<String> {
    if has_failed(ctx.state, node) || !fails_now(ctx, UsedKind::Signal) {
        return None;
    }
    let message = format!(
        "Signal at {} failed when changing aspect. Trains can only pass under signaller control.",
        place_name(&ctx.graph[node])
    );
    record_failure(ctx, node, message.as_str());
    Some(message)
}

/// why: one in a step, as each repair has a message of its own that stops the clock.
pub fn repair_due(ctx: &mut RunnerContext<'_>) {
    let state = &mut *ctx.state;
    let now = state.time;
    let Some(due) = state.failures.iter().position(|f| f.repair_at <= now) else {
        return;
    };
    let repaired = state.failures.remove(due);
    let at = &ctx.graph[repaired.node];
    let text = restored_text(kind_that_failed(at), &place_name(at));
    let message = format!("{text}.");
    announce(
        state,
        ctx.log,
        Announcement {
            level: LogLevel::Info,
            text,
            screen: None,
            message: Some(message),
        },
    );
}

const fn mode_text(mode: DisruptionLevel) -> &'static str {
    match mode {
        DisruptionLevel::None => "No random failures selected",
        DisruptionLevel::Minor => "Minor random failures selected",
        DisruptionLevel::Moderate => "Moderate random failures selected",
        DisruptionLevel::Major => "Major random failures selected",
    }
}

/// why: what has already failed stays failed until its repair, as in RailOS.
pub fn set_failure_mode(ctx: &mut RunnerContext<'_>, mode: DisruptionLevel) {
    if mode == ctx.state.failure_mode {
        return;
    }
    ctx.state.failure_mode = mode;
    ctx.info(mode_text(mode), LineMark::None);
}

#[cfg(test)]
mod tests;
