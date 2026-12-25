//! The performance log's lines and the warnings over the map.

use rail_sim::types::LogLevel;

use crate::session::{NumberedLogLine, ScreenWarning};

pub const LOG_TITLE: &str = "Performance log";
pub const SAVE_LOG: &str = "Save log";
pub const WARNINGS_LABEL: &str = "Warnings";
pub const REMOVE_WARNING_TITLE: &str = "Remove this warning";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineTone {
    Plain,
    Warning,
    Error,
}

pub fn line_tone(level: LogLevel) -> LineTone {
    match level {
        LogLevel::Info => LineTone::Plain,
        LogLevel::Warning => LineTone::Warning,
        LogLevel::Error => LineTone::Error,
    }
}

/// The log, oldest first, as text and tone.
pub fn log_rows(log: &[NumberedLogLine]) -> impl Iterator<Item = (u64, &str, LineTone)> {
    log.iter().map(|numbered| {
        (
            numbered.seq,
            numbered.line.text.as_str(),
            line_tone(numbered.line.level),
        )
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WarningRow {
    pub seq: u64,
    pub text: String,
    /// why: the newest is red and bold.
    pub newest: bool,
    pub remove_label: String,
}

/// why: RailOS §10.1, the warnings newest first.
pub fn warning_rows(warnings: &[ScreenWarning]) -> Vec<WarningRow> {
    warnings
        .iter()
        .rev()
        .enumerate()
        .map(|(i, warning)| WarningRow {
            seq: warning.seq,
            text: warning.text.clone(),
            newest: i == 0,
            remove_label: format!("Remove warning: {}", warning.text),
        })
        .collect()
}

#[cfg(test)]
mod tests;
