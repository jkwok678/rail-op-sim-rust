//! The settings for delays and failures.

use rail_core::js;
use rail_sim::disruptions::DisruptionLevel;
use rail_sim::types::RunState;
use rail_sim::view_types::SimView;

pub const TITLE: &str = "Disruptions";
pub const DELAYS_LABEL: &str = "Random delays";
pub const FAILURES_LABEL: &str = "Random failures";
pub const FAILURE_HOURS_LABEL: &str = "Hours between failures of a train";
pub const FAILURE_HOURS_PLACEHOLDER: &str = "Never";

const MAX_DIGITS: usize = 4;

pub fn level_label(level: DisruptionLevel) -> &'static str {
    match level {
        DisruptionLevel::None => "None",
        DisruptionLevel::Minor => "Minor",
        DisruptionLevel::Moderate => "Moderate",
        DisruptionLevel::Major => "Major",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureRate {
    Hidden,
    /// An input, starting with this text.
    Input(String),
    Shown(String),
}

/// why: RailOS lets this be set only before the start, and then shows it only if it is on.
pub fn failure_rate(view: Option<&SimView>) -> FailureRate {
    let Some(view) = view else {
        return FailureRate::Hidden;
    };
    let hours = view.disruptions.train_failure_hours;
    if view.run == RunState::Prestart {
        let text = (hours > 0.0).then(|| js::number_to_string(hours));
        FailureRate::Input(text.unwrap_or_default())
    } else if hours == 0.0 {
        FailureRate::Hidden
    } else {
        FailureRate::Shown(js::number_to_string(hours))
    }
}

/// The text the input keeps of what was typed, and the hours to set.
pub fn parse_failure_hours(typed: &str) -> (String, f64) {
    let digits: String = typed
        .chars()
        .filter(char::is_ascii_digit)
        .take(MAX_DIGITS)
        .collect();
    let hours = digits.parse().unwrap_or(0.0);
    (digits, hours)
}

#[cfg(test)]
mod tests;
