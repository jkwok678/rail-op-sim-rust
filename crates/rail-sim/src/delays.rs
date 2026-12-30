//! Random delays at stations.

use rail_core::numbers;
use rail_core::timetable::SimTime;

use crate::context::RunnerContext;
use crate::disruptions::DisruptionLevel;
use crate::log::LineMark;
use crate::messages::{Announcement, announce};
use crate::random::{random_below, random_item};
use crate::types::{CommandResult, LogLevel, SimState, TrainId};

const DRAWS: f64 = 10_000.0;

struct DelayChance {
    cutoff: f64,
    factor: f64,
}

const fn chance_of(mode: DisruptionLevel) -> Option<DelayChance> {
    let (cutoff, factor) = match mode {
        DisruptionLevel::None => return None,
        DisruptionLevel::Minor => (2000.0, 1.5),
        DisruptionLevel::Moderate => (3000.0, 3.0),
        DisruptionLevel::Major => (3500.0, 6.0),
    };
    Some(DelayChance { cutoff, factor })
}

/// why: RailOS leaves this long after a delay to any train before the next.
const GAP_S: f64 = 5.0 * 60.0;
const MIN_DELAY_S: f64 = 60.0;
/// why: a delay this long gets one of the reasons below, and a shorter one is always a minor problem.
const LONG_DELAY_MINS: f64 = 10.0;

const FIRST_REASON: &str = "a driver is awaited";

/// why: word for word from RailOS (`TrainUnit.cpp:931`), so its players read the same log.
const REASONS: [&str; 24] = [
    FIRST_REASON,
    "a guard is awaited",
    "of a medical emergency",
    "of a technical problem",
    "of a security issue",
    "of a safety issue",
    "of a disturbance",
    "a train crew member has been taken ill",
    "the driver has been taken ill",
    "the guard has been taken ill",
    "a report has been received concerning safety",
    "a shoe has been lost under the train",
    "of a reported theft",
    "of an incident involving an animal",
    "some luggage has been lost under the train",
    "a minor repair is needed",
    "a suspicious object has to be dealt with safely",
    "a door is stuck open",
    "additional stock has to be attached",
    "a security alert",
    "of a train fault",
    "of an operating incident",
    "safety checks are required",
    "of a shortage of on train crew",
];

const fn selected(mode: DisruptionLevel) -> &'static str {
    match mode {
        DisruptionLevel::None => "No random delays selected",
        DisruptionLevel::Minor => "Minor random delays selected",
        DisruptionLevel::Moderate => "Moderate random delays selected",
        DisruptionLevel::Major => "Major random delays selected",
    }
}

pub fn set_delay_mode(ctx: &mut RunnerContext<'_>, mode: DisruptionLevel) -> CommandResult {
    if mode != ctx.state.delay_mode {
        ctx.state.delay_mode = mode;
        ctx.info(selected(mode), LineMark::None);
    }
    CommandResult::done()
}

pub fn whole_minutes(seconds: f64) -> f64 {
    (seconds / 60.0).floor()
}

fn smaller(a: f64, b: f64) -> f64 {
    if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// How long a draw delays a train.
fn drawn_seconds(DelayChance { cutoff, factor }: &DelayChance, r: f64) -> f64 {
    // why: rounded, as logarithms may differ in the last digits, and a replay must not.
    (60.0 * factor * libm::log(cutoff / r)).round()
}

fn draw_delay(state: &mut SimState) -> f64 {
    let Some(chance) = chance_of(state.delay_mode) else {
        return 0.0;
    };
    let r = random_below(&mut state.random, DRAWS);
    if r == 0.0 || r >= chance.cutoff {
        return 0.0;
    }
    let seconds = drawn_seconds(&chance, r);
    let too_soon = state
        .last_delay_at
        .is_some_and(|last| state.time <= last + GAP_S);
    if seconds < MIN_DELAY_S || too_soon {
        0.0
    } else {
        seconds
    }
}

fn reason_for(state: &mut SimState, mins: f64) -> &'static str {
    if mins == 1.0 {
        "of a minor technical issue"
    } else if mins < LONG_DELAY_MINS {
        "of a minor problem"
    } else {
        random_item(&mut state.random, &REASONS)
            .copied()
            .unwrap_or(FIRST_REASON)
    }
}

fn report(ctx: &mut RunnerContext<'_>, train: TrainId, location: &str, extra_s: f64) {
    let mins = whole_minutes(extra_s);
    if mins < 1.0 {
        return;
    }
    let state = &mut *ctx.state;
    state.last_delay_at = Some(state.time);
    let screen = format!(
        "{} delayed at {location} by {} {}",
        state.trains[train].headcode,
        numbers::to_text(mins),
        if mins == 1.0 { "minute" } else { "minutes" },
    );
    let text = format!("{screen} because {}", reason_for(state, mins));
    announce(
        state,
        ctx.log,
        Announcement {
            level: LogLevel::Warning,
            text,
            screen: Some(screen),
            message: None,
        },
    );
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BookedStop<'a> {
    pub location: &'a str,
    /// why: `None` for a train that started here, which RailOS never delays.
    pub arrived_at: Option<SimTime>,
    pub booked: SimTime,
    pub dwell: f64,
    /// why: when it could leave with no new delay.
    pub release_at: SimTime,
}

/// why: RailOS `TrainUnit.cpp:926-1077`. The time booked at the stop is taken
/// off both the new delay and the one the train brought with it, so most draws
/// come to nothing. Gives when the train may leave, and must be called once a stop.
pub fn delay_departure(
    ctx: &mut RunnerContext<'_>,
    train: TrainId,
    stop: BookedStop<'_>,
) -> SimTime {
    let BookedStop {
        location,
        arrived_at,
        booked,
        dwell,
        release_at,
    } = stop;
    let Some(arrived_at) = arrived_at else {
        ctx.state.trains[train].delay_s = 0.0;
        return release_at;
    };
    // why: the clock drifts by tiny fractions, which would turn four minutes into three when cut to whole ones.
    let stand = numbers::max(booked - arrived_at, dwell).round();
    let drawn = draw_delay(ctx.state);
    let delay = if drawn < stand { 0.0 } else { drawn - stand };
    let delayed = &mut ctx.state.trains[train];
    let carried = numbers::max(0.0, delayed.delay_s - stand);
    let extra = numbers::max(0.0, delay - carried);
    let release = numbers::max(release_at, delayed.working.last_action_at + extra);
    delayed.delay_s = smaller(carried + extra, (release - booked).round());
    let new = smaller(extra, delayed.delay_s);
    report(ctx, train, location, new);
    release
}

/// why: added only as a train departs, or it could be more than the lateness it is taken off.
pub fn count_delay(ctx: &mut RunnerContext<'_>, train: TrainId) {
    let delay_s = ctx.state.trains[train].delay_s;
    let counters = &mut ctx.state.counters;
    // why: adding thirds of a minute can fall just short of a whole one, so the sum is kept to whole seconds.
    counters.random_delay_mins = ((counters.random_delay_mins * 60.0).round() + delay_s) / 60.0;
}

#[cfg(test)]
mod tests;
