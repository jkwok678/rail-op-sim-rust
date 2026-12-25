//! The score and rating of a session.

use rail_core::timetable::SimTime;

use crate::types::{Counters, MaxLateness, ScoringBasis};

/// why: RailOS allows three minutes of barriers down after a train has crossed, and the summary applies it to every crossing still down.
const SUMMARY_ALLOWANCE_S: f64 = 180.0;
/// why: RailOS drops excess crossing time at or under this, so it cannot drag the score on its own.
const MIN_EXCESS_MINS: f64 = 0.1;

#[derive(Debug, Clone, PartialEq)]
pub enum Score {
    Scored { percent: f64, rating: String },
    NotScored { message: &'static str },
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UnreachedLate {
    pub count: f64,
    pub late_mins: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Performance {
    pub score: Score,
    /// why: locations a train has not reached though they were booked before now, for running trains and services not yet started.
    pub unreached: UnreachedLate,
    /// why: the counter plus crossings still down, with anything at or under a tenth of a minute dropped, as RailOS does at summary time.
    pub excess_lc_down_mins: f64,
    pub max_lateness: MaxLateness,
}

pub const NO_SCORE_MESSAGE: &str = "There were no timetabled departures, arrivals or exits so there is insufficient information to provide a performance score or rating";

/// why: RailOS keeps these totals as C++ `float`, so each addition rounds to single precision.
fn single(x: f64) -> f64 {
    f64::from(x as f32)
}

fn excess_lc_down_mins(counters: &Counters, down_since: &[SimTime], now: SimTime) -> f64 {
    let mut excess = single(counters.excess_lc_down_mins);
    for since in down_since {
        let over = now - since - SUMMARY_ALLOWANCE_S;
        if over > 0.0 {
            excess = single(excess + over / 60.0);
        }
    }
    if excess > MIN_EXCESS_MINS {
        excess
    } else {
        0.0
    }
}

fn plain_rating(percent: f64, spad_or_derailed: bool, crashed: bool) -> &'static str {
    match percent {
        100.0 => "Perfect!",
        95.0.. => "Excellent",
        90.0.. => "Very good",
        80.0.. => "Good",
        70.0.. => "Fair",
        60.0.. => "Unacceptable",
        50.0.. => "Poor",
        40.0.. => "Bad",
        30.0.. => "Very bad",
        20.0.. => "Terrible",
        10.0.. => "Appalling",
        5.0.. if spad_or_derailed => "Disastrous - potential loss of life",
        5.0.. => "Dire",
        _ if crashed => "Catastrophic - loss of life",
        _ => "Abysmal",
    }
}

/// why: RailOS makes no excuse for a good score, a loss of life or the very lowest rating.
fn failure_note(percent: f64, spad_or_derailed: bool, train_failures: f64) -> &'static str {
    let excused = (5.0..70.0).contains(&percent) && !(percent < 10.0 && spad_or_derailed);
    if !excused || train_failures == 0.0 {
        ""
    } else if train_failures == 1.0 {
        ", though the failure would account for some poor performance"
    } else {
        ", though the failures would account for some poor performance"
    }
}

pub fn rating_for(
    percent: f64,
    spad_or_derailed: bool,
    crashed: bool,
    train_failures: f64,
) -> String {
    let rating = plain_rating(percent, spad_or_derailed, crashed);
    let note = failure_note(percent, spad_or_derailed, train_failures);
    format!("{rating}{note}")
}

/// why: RailOS `SendPerformanceSummary`. `events` counts arrivals, departures
/// and exits, passes left out, with each unreached arrival standing for one.
pub fn overall_score(c: &Counters, unreached: UnreachedLate, excess_mins: f64) -> Score {
    let events = c.on_time_arrivals
        + c.late_arrivals
        + c.early_arrivals
        + c.on_time_deps
        + c.late_deps
        + unreached.count
        + c.early_exits
        + c.late_exits
        + c.on_time_exits;
    let spad_or_derailed = c.spads > 0.0 || c.derailments > 0.0;
    let crashed = c.crashed_trains > 0.0;
    if events == 0.0 && !spad_or_derailed && !crashed {
        return Score::NotScored {
            message: NO_SCORE_MESSAGE,
        };
    }
    // why: a crash overrides a SPAD or derailment, which override the formula.
    let percent = if crashed {
        0.0
    } else if spad_or_derailed {
        5.0
    } else if events > 0.0 {
        formula(c, unreached, excess_mins, events)
    } else {
        100.0
    };
    Score::Scored {
        percent,
        rating: rating_for(percent, spad_or_derailed, crashed, c.train_failures),
    }
}

fn formula(c: &Counters, unreached: UnreachedLate, excess_mins: f64, events: f64) -> f64 {
    // why: C++ keeps this as an `int`, so the fraction of a minute is dropped.
    let arrival_and_departure_late_mins = f64::max(
        0.0,
        (c.tot_late_arr_mins + c.tot_late_dep_mins).trunc() - c.random_delay_mins.trunc(),
    );
    let late_mins = arrival_and_departure_late_mins
        + unreached.late_mins
        + c.tot_late_exit_mins
        + (c.other_missed_events + c.skipped_events + c.unexpected_exits + excess_mins) * 15.0;
    let late_factor = libm::exp((-0.1732 * late_mins) / events);
    let fault_factor =
        libm::exp((-17.33 * (c.missed_stops + c.spad_risks + c.incorrect_exits)) / events);
    (100.0 * (late_factor * fault_factor)).trunc()
}

/// why: everything the summary shows that depends on the clock, from the view alone, so the panel and a saved file give the same figures.
pub fn performance_at(time: SimTime, counters: &Counters, scoring: &ScoringBasis) -> Performance {
    let count = scoring.unreached.count;
    let unreached = UnreachedLate {
        count,
        late_mins: single((count * time - scoring.unreached.booked_sum) / 60.0),
    };
    let excess = excess_lc_down_mins(counters, &scoring.crossings_down_since, time);
    Performance {
        score: overall_score(counters, unreached, excess),
        unreached,
        excess_lc_down_mins: excess,
        max_lateness: scoring.max_lateness.clone(),
    }
}

#[cfg(test)]
mod tests;
