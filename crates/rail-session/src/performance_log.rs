//! The performance log as a file.
//!
//! why: RailOS writes its performance log to a file as it goes, then its
//! summary, overall score and rating when operation stops (`SendPerformanceSummary`,
//! `TrainUnit.cpp:21999`). This builds the same text from what the engine holds.

use rail_core::js;
use rail_core::timetable::{SimTime, format_sim_time};
use rail_sim::score::{Score, performance_at};
use rail_sim::types::LogLine;
use rail_sim::view_types::SimView;

use crate::file_stamp::{FileTime, file_stamp, replace_refused};
use crate::performance_summary::{
    EventSummaryRow, ScoredSummary, one_decimal, summarise_performance,
};

const STARS: &str = "***************************************";

#[derive(Debug, Clone, Copy)]
pub struct PerformanceLogInput<'a> {
    pub lines: &'a [LogLine],
    /// why: true when the session was resumed without its first lines.
    pub cut: bool,
    /// why: the file's first lines name the timetable and the time it starts.
    pub timetable_title: Option<&'a str>,
    pub start_time: SimTime,
    pub view: &'a SimView,
}

fn count_of(n: f64, singular: &str, plural: &str) -> String {
    let noun = if n == 1.0 { singular } else { plural };
    format!("{} {noun}", js::number_to_string(n))
}

/// why: one RailOS group is on-time, late and (where a train can be early) early, each worded for one or many.
fn event_lines(row: &EventSummaryRow, noun: &str, nouns: &str) -> Vec<String> {
    let mut lines = vec![count_of(
        row.on_time,
        &format!("on-time {noun}"),
        &format!("on-time {nouns}"),
    )];
    let spread = |n: f64, mins: f64, kind: &str| {
        let count = js::number_to_string(n);
        if n > 1.0 {
            format!(
                "{count} {kind} {nouns} (average {} min)",
                one_decimal(mins / n)
            )
        } else if n == 1.0 {
            format!("{count} {kind} {noun} ({} min)", one_decimal(mins))
        } else {
            format!("{count} {kind} {nouns}")
        }
    };
    lines.push(spread(row.late, row.late_mins, "late"));
    if let (Some(early), Some(mins)) = (row.early, row.early_mins) {
        lines.push(spread(early, mins, "early"));
    }
    lines
}

/// why: RailOS's own wording, including the two spaces it puts before the line when there are several minutes.
fn max_lateness_line(mins: f64, line: Option<&str>) -> String {
    let line = line.unwrap_or("null");
    let count = js::number_to_string(mins);
    if mins == 1.0 {
        format!("Maximum lateness 1 minute ({line})")
    } else if mins > 0.0 {
        format!("Maximum lateness {count} minutes  ({line})")
    } else {
        format!("Maximum lateness {count} minutes")
    }
}

fn summary_lines(view: &SimView, summary: &ScoredSummary) -> Vec<String> {
    let counters = &view.counters;
    let excess = performance_at(view.time, counters, &view.scoring).excess_lc_down_mins;
    let random_delay_mins = counters.random_delay_mins.trunc();
    let [arrivals, passes, departures, exits] = &summary.summary.events;
    let mut lines = event_lines(arrivals, "arrival", "arrivals");
    lines.extend(event_lines(passes, "pass", "passes"));
    lines.extend(event_lines(exits, "exit", "exits"));
    lines.extend(event_lines(departures, "departure", "departures"));
    lines.push(max_lateness_line(
        summary.max_lateness.mins,
        summary.max_lateness.line.as_deref(),
    ));
    if excess > 0.0 {
        lines.push(format!(
            "{} excess minutes of level crossing barrier down time",
            one_decimal(excess)
        ));
    }
    if random_delay_mins > 0.0 {
        lines.push(format!(
            "{} minutes lost due to random delays when stopped at locations",
            js::number_to_string(random_delay_mins)
        ));
    }
    lines.extend([
        count_of(counters.missed_stops, "missed stop", "missed stops"),
        count_of(
            counters.other_missed_events,
            "other missed event",
            "other missed events",
        ),
        count_of(
            counters.skipped_events,
            "skipped timetable event",
            "skipped timetable events",
        ),
        count_of(
            counters.unexpected_exits,
            "unexpected train exit",
            "unexpected train exits",
        ),
        count_of(
            counters.incorrect_exits,
            "incorrect train exit",
            "incorrect train exits",
        ),
        count_of(counters.train_failures, "train failure", "train failures"),
    ]);
    if summary.train_failure_hours > 0.0 {
        lines.push(count_of(
            summary.train_failure_hours,
            "hour mean time between train failures",
            "hours mean time between train failures",
        ));
    }
    if let Some(unreached) = summary.unreached {
        lines.push(format!(
            "{} locations that trains failed to reach (average lateness {} min)",
            js::number_to_string(unreached.count),
            one_decimal(unreached.average_late_mins)
        ));
    }
    lines.extend([
        count_of(counters.spad_risks, "SPAD risk", "SPAD risks"),
        count_of(counters.spads, "SPAD", "SPADs"),
        count_of(counters.derailments, "derailment", "derailments"),
        count_of(counters.crashed_trains, "crashed train", "crashed trains"),
    ]);
    lines
}

pub fn performance_log_text(input: PerformanceLogInput<'_>) -> String {
    let summary = summarise_performance(input.view);
    let mut text = vec!["Performance Log:".to_owned()];
    if let Some(title) = input.timetable_title.filter(|title| !title.is_empty()) {
        text.push(format!("Timetable: {title}"));
    }
    text.push(format!(
        "Start Time: {}",
        format_sim_time(input.start_time, false)
    ));
    if input.cut {
        text.push("Earlier lines of the log are not in this file.".to_owned());
    }
    let verdict = match &summary.score {
        Score::Scored { percent, rating } => format!(
            "Overall score: {}%\nOverall rating: {rating}",
            js::number_to_string(*percent)
        ),
        Score::NotScored { message } => (*message).to_owned(),
    };
    text.extend(input.lines.iter().map(|line| line.text.clone()));
    text.extend(["", "", STARS, "", "Performance summary:"].map(str::to_owned));
    text.extend(summary_lines(input.view, &summary));
    text.extend(["", STARS, "", &verdict, "", STARS].map(str::to_owned));
    text.join("\n")
}

/// why: RailOS names it `Log dd-mm-yyyy hh.nn.ss; Railway; Timetable.txt`, and a name cannot hold the characters it avoids.
pub fn performance_log_file_name(at: &FileTime, timetable_title: Option<&str>) -> String {
    let stamp = file_stamp(at);
    let title = timetable_title.map(replace_refused);
    match title.as_deref().map(js::trim) {
        Some(title) if !title.is_empty() => format!("Log {stamp}; {title}.txt"),
        _ => format!("Log {stamp}.txt"),
    }
}

#[cfg(test)]
mod tests;
