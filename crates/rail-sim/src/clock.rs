//! The timetable clock: its step, its speeds and what may move it.

use rail_core::js;

use crate::types::RunState;

/// why: seconds of timetable time per step. The engine never reads a wall
/// clock, so the same session plays out identically at any speed and frame rate.
pub const SIM_DT: f64 = 0.1;

/// why: ordered slowest first, so stepping the clock moves exactly one rung.
pub const SPEEDS: [f64; 9] = [0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

/// why: matches RailOS `InterfaceUnit.cpp:20051-20088`. In the order of `SPEEDS`.
const SPEED_LOG_TEXT: [&str; SPEEDS.len()] = [
    "Timetable clock speed changed to one sixteenth normal",
    "Timetable clock speed changed to one eighth normal",
    "Timetable clock speed changed to quarter normal",
    "Timetable clock speed changed to half normal",
    "Timetable clock speed changed to normal",
    "Timetable clock speed changed to twice normal",
    "Timetable clock speed changed to four times normal",
    "Timetable clock speed changed to eight times normal",
    "Timetable clock speed changed to sixteen times normal",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedStep {
    Slower,
    Faster,
}

/// The log line for a speed, or `None` for one that is not offered.
pub fn clock_speed_log_text(speed: f64) -> Option<&'static str> {
    SPEEDS
        .iter()
        .zip(SPEED_LOG_TEXT)
        .find_map(|(offered, text)| (*offered == speed).then_some(text))
}

/// why: matches RailOS `InterfaceUnit.cpp:20092-20111`.
pub fn clock_jump_log_text(minutes: f64) -> String {
    let hours = js::number_to_string((minutes / 60.0).floor());
    let mins = js::number_to_string(minutes % 60.0);
    if hours == "0" {
        format!("Timetable clock incremented by {mins}m")
    } else if mins == "0" {
        format!("Timetable clock incremented by {hours}h")
    } else {
        format!("Timetable clock incremented by {hours}h {mins}m")
    }
}

pub fn step_speed(speed: f64, step: SpeedStep) -> f64 {
    let last = SPEEDS.len() - 1;
    let at = SPEEDS.iter().position(|s| *s >= speed).unwrap_or(last);
    let next = match step {
        SpeedStep::Slower => at.saturating_sub(1),
        SpeedStep::Faster => (at + 1).min(last),
    };
    SPEEDS.get(next).copied().unwrap_or(speed)
}

pub fn after_run(run: RunState) -> Option<RunState> {
    match run {
        RunState::Running => None,
        RunState::Prestart | RunState::Paused => Some(RunState::Running),
    }
}

pub fn after_pause(run: RunState) -> Option<RunState> {
    match run {
        RunState::Running => Some(RunState::Paused),
        RunState::Prestart | RunState::Paused => None,
    }
}

/// why: RailOS adds its +1m, +10m and +1h buttons up, so any whole number of minutes forward is a jump.
pub fn is_jump_minutes(minutes: f64) -> bool {
    const LARGEST_SAFE: f64 = 9_007_199_254_740_991.0;
    minutes > 0.0 && minutes <= LARGEST_SAFE && minutes.fract() == 0.0
}

/// why: RailOS enables the clock adjust panel only in PreStart or Paused (`InterfaceUnit.cpp:9436-9445`).
pub fn can_jump_clock(run: RunState) -> bool {
    run != RunState::Running
}

#[cfg(test)]
mod tests;
