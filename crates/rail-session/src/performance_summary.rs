//! The scorecard: what the counters add up to, and how it is worded.

use rail_core::js;
use rail_sim::score::{Score, performance_at};
use rail_sim::types::{Counters, MaxLateness};
use rail_sim::view_types::SimView;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventSummaryRow {
    pub label: &'static str,
    pub on_time: f64,
    pub late: f64,
    pub early: Option<f64>,
    pub late_mins: f64,
    pub early_mins: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncidentSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncidentUnit {
    Count,
    Minutes,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IncidentRow {
    pub label: &'static str,
    pub value: f64,
    pub severity: IncidentSeverity,
    /// why: minutes go through `format_minutes`; a count is shown as a bare number.
    pub unit: IncidentUnit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeadlinePart {
    pub text: String,
    /// why: `None` is neutral; a severity only colours a part that needs attention.
    pub severity: Option<IncidentSeverity>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PerformanceSummary {
    /// Arrivals, passes, departures and exits.
    pub events: [EventSummaryRow; 4],
    pub timed: f64,
    pub on_time: f64,
    pub punctuality: Option<f64>,
    pub incidents: Vec<IncidentRow>,
    /// why: crashed trains are left out. The engine counts trains, not events
    /// (a collision adds 2), so they get their own headline part.
    pub incident_count: f64,
    pub headline: Vec<HeadlinePart>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnreachedSummary {
    pub count: f64,
    pub average_late_mins: f64,
}

/// why: the counters alone say nothing of late locations or the score, which need the clock.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoredSummary {
    pub summary: PerformanceSummary,
    pub score: Score,
    /// why: `None` when there are none, as RailOS says nothing then.
    pub unreached: Option<UnreachedSummary>,
    pub max_lateness: MaxLateness,
    /// why: 0 when trains cannot fail, as the setting itself is.
    pub train_failure_hours: f64,
}

/// why: the whole summary from the view, as RailOS writes it on stopping. The
/// excess crossing time is the one the score used, so the two agree.
pub fn summarise_performance(view: &SimView) -> ScoredSummary {
    let performance = performance_at(view.time, &view.counters, &view.scoring);
    let (count, late_mins) = (performance.unreached.count, performance.unreached.late_mins);
    let mut summary = summarise_counters(&Counters {
        excess_lc_down_mins: performance.excess_lc_down_mins,
        ..view.counters.clone()
    });
    let score_text = match &performance.score {
        Score::Scored { percent, .. } => format!("Score {}%", js::number_to_string(*percent)),
        Score::NotScored { .. } => "No score".to_owned(),
    };
    summary.headline.insert(
        0,
        HeadlinePart {
            text: score_text,
            severity: None,
        },
    );
    let warning = |label, value, unit| IncidentRow {
        label,
        value,
        severity: IncidentSeverity::Warning,
        unit,
    };
    summary.incidents.extend([
        warning(
            "Skipped timetable events",
            view.counters.skipped_events,
            IncidentUnit::Count,
        ),
        warning(
            "Random delays",
            view.counters.random_delay_mins.trunc(),
            IncidentUnit::Minutes,
        ),
        warning(
            "Train failures",
            view.counters.train_failures,
            IncidentUnit::Count,
        ),
    ]);
    ScoredSummary {
        summary,
        score: performance.score,
        unreached: (count > 0.0).then_some(UnreachedSummary {
            count,
            average_late_mins: late_mins / count,
        }),
        max_lateness: performance.max_lateness,
        train_failure_hours: view.disruptions.train_failure_hours,
    }
}

fn event_rows(c: &Counters) -> [EventSummaryRow; 4] {
    [
        EventSummaryRow {
            label: "Arrivals",
            on_time: c.on_time_arrivals,
            late: c.late_arrivals,
            early: Some(c.early_arrivals),
            late_mins: c.tot_late_arr_mins,
            early_mins: Some(c.tot_early_arr_mins),
        },
        EventSummaryRow {
            label: "Passes",
            on_time: c.on_time_passes,
            late: c.late_passes,
            early: Some(c.early_passes),
            late_mins: c.tot_late_pass_mins,
            early_mins: Some(c.tot_early_pass_mins),
        },
        EventSummaryRow {
            label: "Departures",
            on_time: c.on_time_deps,
            late: c.late_deps,
            early: None,
            late_mins: c.tot_late_dep_mins,
            early_mins: None,
        },
        EventSummaryRow {
            label: "Exits",
            on_time: c.on_time_exits,
            late: c.late_exits,
            early: Some(c.early_exits),
            late_mins: c.tot_late_exit_mins,
            early_mins: Some(c.tot_early_exit_mins),
        },
    ]
}

fn incident_rows(c: &Counters) -> Vec<IncidentRow> {
    use IncidentSeverity::{Error, Warning};
    let count = |label, value, severity| IncidentRow {
        label,
        value,
        severity,
        unit: IncidentUnit::Count,
    };
    vec![
        count("Missed stops", c.missed_stops, Warning),
        count("Other missed events", c.other_missed_events, Warning),
        count("Unexpected exits", c.unexpected_exits, Warning),
        count("Incorrect exits", c.incorrect_exits, Warning),
        count("SPADs", c.spads, Error),
        count("SPAD risks", c.spad_risks, Warning),
        count("Derailments", c.derailments, Error),
        count("Crashed trains", c.crashed_trains, Error),
        IncidentRow {
            label: "Excess crossing-down time",
            value: c.excess_lc_down_mins,
            severity: Warning,
            unit: IncidentUnit::Minutes,
        },
    ]
}

fn counted(n: f64, one: &str, many: &str) -> String {
    let noun = if n == 1.0 { one } else { many };
    format!("{} {noun}", js::number_to_string(n))
}

fn headline(c: &Counters, punctuality: Option<f64>, incidents: f64) -> Vec<HeadlinePart> {
    let part = |text, severity| HeadlinePart { text, severity };
    let incident_severity = if c.spads > 0.0 {
        Some(IncidentSeverity::Error)
    } else {
        (incidents > 0.0).then_some(IncidentSeverity::Warning)
    };
    let mut parts = vec![
        part(format!("{} on time", format_punctuality(punctuality)), None),
        part(
            counted(incidents, "incident", "incidents"),
            incident_severity,
        ),
    ];
    for (trains, happened) in [(c.derailments, "derailed"), (c.crashed_trains, "crashed")] {
        if trains > 0.0 {
            parts.push(part(
                format!("{} {happened}", counted(trains, "train", "trains")),
                Some(IncidentSeverity::Error),
            ));
        }
    }
    let crossing = format_minutes(c.excess_lc_down_mins);
    if crossing != "0 min" {
        parts.push(part(
            format!("{crossing} excess crossing time"),
            Some(IncidentSeverity::Warning),
        ));
    }
    parts
}

pub fn summarise_counters(c: &Counters) -> PerformanceSummary {
    let events = event_rows(c);
    let mut on_time = 0.0;
    let mut timed = 0.0;
    for row in &events {
        on_time += row.on_time;
        timed += row.on_time + row.late + row.early.unwrap_or(0.0);
    }
    let punctuality = (timed != 0.0).then_some(on_time / timed);
    let incident_count = c.missed_stops
        + c.other_missed_events
        + c.unexpected_exits
        + c.incorrect_exits
        + c.spads
        + c.spad_risks;
    PerformanceSummary {
        events,
        timed,
        on_time,
        punctuality,
        incidents: incident_rows(c),
        incident_count,
        headline: headline(c, punctuality, incident_count),
    }
}

/// why: "—" before any timed event, so 0% is not shown for a session that has not started.
pub fn format_punctuality(punctuality: Option<f64>) -> String {
    match punctuality {
        None => "—".to_owned(),
        Some(p) => format!("{}%", js::number_to_string(js::round(p * 100.0))),
    }
}

/// `n.toFixed(1)`.
///
/// why: an exact half goes away from zero, where Rust's formatting goes to the even digit.
pub(crate) fn one_decimal(n: f64) -> String {
    let size = n.abs();
    let quarters = size * 4.0;
    let halfway = quarters.fract() == 0.0 && quarters % 2.0 != 0.0;
    let digits = if halfway {
        format!("{:.1}", ((size * 10.0).floor() + 1.0) / 10.0)
    } else {
        format!("{size:.1}")
    };
    if n < 0.0 {
        format!("-{digits}")
    } else {
        digits
    }
}

/// why: one decimal only when fractional, so 12 stays "12 min" and 2.5 is not rounded away.
pub fn format_minutes(m: f64) -> String {
    let rounded = js::round(m * 10.0) / 10.0;
    if rounded.fract() == 0.0 {
        // why: adding zero turns -0 into 0.
        format!("{} min", js::number_to_string(rounded + 0.0))
    } else {
        format!("{} min", one_decimal(rounded))
    }
}

/// why: RailOS says "1 minute" and "2 minutes".
pub fn format_whole_minutes(m: f64) -> String {
    counted(m, "minute", "minutes")
}

impl IncidentRow {
    pub fn value_text(&self) -> String {
        match self.unit {
            IncidentUnit::Count => js::number_to_string(self.value),
            IncidentUnit::Minutes => format_minutes(self.value),
        }
    }
}

/// The headings of the events table. The first column has no visible one.
pub const EVENT_COLUMNS: [&str; 6] = [
    "Event",
    "On time",
    "Late",
    "Early",
    "Late min Σ",
    "Early min Σ",
];
pub const LATE_MINUTES_TITLE: &str = "Total minutes late";
pub const EARLY_MINUTES_TITLE: &str = "Total minutes early";
pub const SUMMARY_TITLE: &str = "Performance summary";

/// A row of the events table, one cell for each of `EVENT_COLUMNS`.
pub fn event_cells(row: &EventSummaryRow) -> [String; 6] {
    let number = js::number_to_string;
    let optional = |n: Option<f64>| n.map_or_else(|| "—".to_owned(), number);
    [
        row.label.to_owned(),
        number(row.on_time),
        number(row.late),
        optional(row.early),
        number(row.late_mins),
        optional(row.early_mins),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScoreLine {
    /// Shown as "Score ", the percentage, then " · " and the rating.
    Scored {
        percent: String,
        rating: String,
    },
    NotScored(&'static str),
}

/// A line of the totals under the events table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotalRow {
    pub label: &'static str,
    pub value: String,
    /// why: `None` with `muted` unset is a plain figure.
    pub severity: Option<IncidentSeverity>,
    pub muted: bool,
}

impl ScoredSummary {
    pub fn score_line(&self) -> ScoreLine {
        match &self.score {
            Score::Scored { percent, rating } => ScoreLine::Scored {
                percent: format!("{}%", js::number_to_string(*percent)),
                rating: rating.clone(),
            },
            Score::NotScored { message } => ScoreLine::NotScored(message),
        }
    }

    pub fn total_rows(&self) -> Vec<TotalRow> {
        let row = |label, value, severity| TotalRow {
            label,
            value,
            severity,
            muted: false,
        };
        let mut rows: Vec<TotalRow> = self
            .summary
            .incidents
            .iter()
            .map(|item| TotalRow {
                label: item.label,
                value: item.value_text(),
                severity: (item.value > 0.0).then_some(item.severity),
                muted: item.value <= 0.0,
            })
            .collect();
        if let Some(unreached) = self.unreached {
            rows.push(row(
                "Locations trains failed to reach",
                format!(
                    "{} (average {} late)",
                    js::number_to_string(unreached.count),
                    format_minutes(unreached.average_late_mins)
                ),
                Some(IncidentSeverity::Warning),
            ));
        }
        if self.train_failure_hours > 0.0 {
            rows.push(row(
                "Mean hours between train failures",
                js::number_to_string(self.train_failure_hours),
                None,
            ));
        }
        rows.push(row(
            "Maximum lateness",
            format_whole_minutes(self.max_lateness.mins),
            None,
        ));
        rows
    }
}

#[cfg(test)]
mod tests;
