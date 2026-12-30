//! The performance log, and the counters its lines change.

use rail_core::numbers;
use rail_core::timetable::{SimTime, format_sim_time};

use crate::types::{Counters, LogLevel, LogLine};

fn clock_text(time: SimTime) -> String {
    format_sim_time(time, true)
}

/// why: whole minutes, truncated toward zero, so 59 seconds late is still on time.
fn minutes_late(now: SimTime, booked: SimTime) -> f64 {
    ((now - booked) / 60.0).trunc()
}

fn lateness_text(mins: f64) -> String {
    if mins == 0.0 {
        return " on time".to_owned();
    }
    let n = mins.abs();
    let unit = if n == 1.0 { "minute" } else { "minutes" };
    let side = if mins > 0.0 { "late" } else { "early" };
    format!(" {} {unit} {side}", numbers::to_text(n))
}

/// How RailOS flags a line it also shows on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineMark {
    #[default]
    None,
    /// A `W` action.
    Warning,
    /// An action the player chose to be reminded of.
    Reminder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimedKind {
    Arrival,
    Pass,
    Departure,
    Exit,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PerformanceLog {
    pub lines: Vec<LogLine>,
}

impl PerformanceLog {
    pub fn new() -> Self {
        Self::default()
    }

    fn add(
        &mut self,
        time: SimTime,
        level: LogLevel,
        text: &str,
        screen: Option<&str>,
        reminder: bool,
    ) {
        let prefix = if reminder {
            " REMINDER:"
        } else {
            match level {
                LogLevel::Error => " ERROR:",
                LogLevel::Warning => " WARNING:",
                LogLevel::Info => ":",
            }
        };
        let clock = clock_text(time);
        self.lines.push(LogLine {
            time,
            level,
            text: format!("{clock}{prefix} {text}"),
            // why: the on-screen text never carries the level word, as in RailOS `Display->WarningLog`.
            screen: screen.map(|screen| format!("{clock}: {screen}")),
        });
    }

    /// why: RailOS turns the normal line of a `W` action into a warning, rather than adding a second.
    /// `LogAction` writes `REMINDER:` for a chosen action and counts nothing differently. Both are shown on screen.
    pub fn info(&mut self, time: SimTime, text: impl Into<String>, mark: LineMark) {
        let text = &text.into();
        match mark {
            LineMark::None => self.add(time, LogLevel::Info, text, None, false),
            LineMark::Warning => self.add(time, LogLevel::Warning, text, Some(text), false),
            LineMark::Reminder => self.add(time, LogLevel::Info, text, Some(text), true),
        }
    }

    /// why: a warning RailOS keeps in the log only.
    pub fn warning(&mut self, time: SimTime, text: impl Into<String>) {
        self.add(time, LogLevel::Warning, &text.into(), None, false);
    }

    /// why: a line RailOS also sends to `Display->WarningLog`, which is the one place the player is told while the map is in view.
    pub fn warning_on_screen(&mut self, time: SimTime, text: impl Into<String>) {
        let text = &text.into();
        self.add(time, LogLevel::Warning, text, Some(text), false);
    }

    pub fn error(&mut self, time: SimTime, text: impl Into<String>) {
        self.add(time, LogLevel::Error, &text.into(), None, false);
    }

    /// why: as `warning_on_screen`, for a RailOS line that is an error in the log but still shown on screen.
    pub fn error_on_screen(&mut self, time: SimTime, text: impl Into<String>) {
        let text = &text.into();
        self.add(time, LogLevel::Error, text, Some(text), false);
    }

    /// why: for a line whose words on screen are not the ones in the log.
    pub fn shown(
        &mut self,
        time: SimTime,
        level: LogLevel,
        text: impl Into<String>,
        screen: impl Into<String>,
    ) {
        self.add(time, level, &text.into(), Some(&screen.into()), false);
    }

    pub fn timed(
        &mut self,
        counters: &mut Counters,
        time: SimTime,
        booked: SimTime,
        text: impl Into<String>,
        kind: TimedKind,
        mark: LineMark,
    ) {
        let mins = minutes_late(time, booked);
        count(counters, kind, mins);
        let mut text = text.into();
        text.push_str(&lateness_text(mins));
        self.info(time, text, mark);
    }
}

fn count(c: &mut Counters, kind: TimedKind, mins: f64) {
    let on_time = mins == 0.0;
    let late = mins > 0.0;
    let event = match kind {
        TimedKind::Arrival if on_time => &mut c.on_time_arrivals,
        TimedKind::Arrival if late => &mut c.late_arrivals,
        TimedKind::Arrival => &mut c.early_arrivals,
        TimedKind::Pass if on_time => &mut c.on_time_passes,
        TimedKind::Pass if late => &mut c.late_passes,
        TimedKind::Pass => &mut c.early_passes,
        TimedKind::Departure if late => &mut c.late_deps,
        // why: a train cannot leave early, so an early departure counts as on time.
        TimedKind::Departure => &mut c.on_time_deps,
        TimedKind::Exit if on_time => &mut c.on_time_exits,
        TimedKind::Exit if late => &mut c.late_exits,
        TimedKind::Exit => &mut c.early_exits,
    };
    *event += 1.0;

    let (late_mins, early_mins) = match kind {
        TimedKind::Arrival => (&mut c.tot_late_arr_mins, Some(&mut c.tot_early_arr_mins)),
        TimedKind::Pass => (&mut c.tot_late_pass_mins, Some(&mut c.tot_early_pass_mins)),
        TimedKind::Departure => (&mut c.tot_late_dep_mins, None),
        TimedKind::Exit => (&mut c.tot_late_exit_mins, Some(&mut c.tot_early_exit_mins)),
    };
    *late_mins += mins.max(0.0);
    if let Some(early_mins) = early_mins {
        *early_mins += (-mins).max(0.0);
    }
}

#[cfg(test)]
mod tests;
