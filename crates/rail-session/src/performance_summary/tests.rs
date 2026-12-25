use rail_sim::score::Score;
use rail_sim::types::{Counters, ScoringBasis, Unreached};
use rail_sim::view_types::{DisruptionsView, SimView};

use super::*;
use crate::test_fixtures::sim_view;

fn part(text: &str, severity: Option<IncidentSeverity>) -> HeadlinePart {
    HeadlinePart {
        text: text.to_owned(),
        severity,
    }
}

const ERROR: Option<IncidentSeverity> = Some(IncidentSeverity::Error);
const WARNING: Option<IncidentSeverity> = Some(IncidentSeverity::Warning);

fn incident(summary: &ScoredSummary, label: &str) -> Option<(f64, IncidentUnit)> {
    summary
        .summary
        .incidents
        .iter()
        .find(|row| row.label == label)
        .map(|row| (row.value, row.unit))
}

fn half_past_six(counters: Counters) -> SimView {
    SimView {
        time: 6.0 * 3600.0 + 30.0 * 60.0,
        counters,
        ..sim_view()
    }
}

#[test]
fn has_null_punctuality_and_no_incidents_when_nothing_happened() {
    let summary = summarise_counters(&Counters::default());
    assert_eq!((summary.timed, summary.on_time), (0.0, 0.0));
    assert_eq!(summary.punctuality, None);
    assert_eq!(summary.incident_count, 0.0);
    let cells: Vec<String> = summary
        .events
        .iter()
        .map(|row| event_cells(row).join(" "))
        .collect();
    assert_eq!(
        cells,
        [
            "Arrivals 0 0 0 0 0",
            "Passes 0 0 0 0 0",
            "Departures 0 0 — 0 —",
            "Exits 0 0 0 0 0",
        ]
    );
    let labels: Vec<_> = summary.incidents.iter().map(|row| row.label).collect();
    assert_eq!(
        labels,
        [
            "Missed stops",
            "Other missed events",
            "Unexpected exits",
            "Incorrect exits",
            "SPADs",
            "SPAD risks",
            "Derailments",
            "Crashed trains",
            "Excess crossing-down time",
        ]
    );
    assert_eq!(
        summary.headline,
        [part("— on time", None), part("0 incidents", None)]
    );
}

#[test]
fn summarises_mixed_events_and_keeps_crossing_minutes_out_of_the_incidents() {
    let summary = summarise_counters(&Counters {
        on_time_arrivals: 5.0,
        late_arrivals: 2.0,
        early_arrivals: 1.0,
        tot_late_arr_mins: 7.0,
        tot_early_arr_mins: 2.0,
        on_time_passes: 3.0,
        late_passes: 1.0,
        tot_late_pass_mins: 3.0,
        on_time_deps: 4.0,
        late_deps: 1.0,
        tot_late_dep_mins: 5.0,
        on_time_exits: 2.0,
        early_exits: 1.0,
        tot_early_exit_mins: 1.0,
        missed_stops: 1.0,
        other_missed_events: 2.0,
        unexpected_exits: 1.0,
        spads: 1.0,
        spad_risks: 1.0,
        crashed_trains: 2.0,
        excess_lc_down_mins: 4.5,
        ..Counters::default()
    });
    assert_eq!((summary.on_time, summary.timed), (14.0, 20.0));
    assert_eq!(format_punctuality(summary.punctuality), "70%");
    assert_eq!(summary.incident_count, 6.0);
    assert_eq!(
        summary.headline,
        [
            part("70% on time", None),
            part("6 incidents", ERROR),
            part("2 trains crashed", ERROR),
            part("4.5 min excess crossing time", WARNING),
        ]
    );
}

#[test]
fn flags_crossing_problems_and_a_single_crashed_train_in_the_headline() {
    let summary = summarise_counters(&Counters {
        on_time_arrivals: 1.0,
        missed_stops: 1.0,
        derailments: 2.0,
        crashed_trains: 1.0,
        excess_lc_down_mins: 0.02,
        ..Counters::default()
    });
    assert_eq!(
        summary.headline,
        [
            part("100% on time", None),
            part("1 incident", WARNING),
            part("2 trains derailed", ERROR),
            part("1 train crashed", ERROR),
        ]
    );
    let crossing = summarise_counters(&Counters {
        excess_lc_down_mins: 3.0,
        ..Counters::default()
    });
    assert_eq!(
        crossing.headline.last(),
        Some(&part("3 min excess crossing time", WARNING))
    );
}

#[test]
fn formats_punctuality_and_minutes() {
    assert_eq!(format_punctuality(None), "—");
    assert_eq!(format_punctuality(Some(0.0)), "0%");
    assert_eq!(format_punctuality(Some(0.924)), "92%");
    assert_eq!(format_punctuality(Some(0.925)), "93%");
    assert_eq!(format_punctuality(Some(1.0)), "100%");
    let minutes = [0.0, 12.0, 2.5, 1.0 / 3.0, 2.04, -0.01].map(format_minutes);
    assert_eq!(
        minutes,
        ["0 min", "12 min", "2.5 min", "0.3 min", "2 min", "0 min"]
    );
    let whole = [1.0, 0.0, 12.0].map(format_whole_minutes);
    assert_eq!(whole, ["1 minute", "0 minutes", "12 minutes"]);
}

#[test]
fn rounds_one_decimal_as_to_fixed_does() {
    let written = [0.25, 0.75, 2.25, 0.05, 1.45, 3.0].map(one_decimal);
    assert_eq!(written, ["0.3", "0.8", "2.3", "0.1", "1.4", "3.0"]);
}

#[test]
fn has_no_score_before_any_event_and_says_so() {
    let summary = summarise_performance(&sim_view());
    assert!(matches!(summary.score_line(), ScoreLine::NotScored(_)));
    assert_eq!(
        summary.summary.headline.first(),
        Some(&part("No score", None))
    );
    assert_eq!(summary.unreached, None);
    assert_eq!(
        (summary.max_lateness.mins, summary.max_lateness.line),
        (0.0, None)
    );
}

#[test]
fn puts_the_score_first_and_adds_skipped_events() {
    let summary = summarise_performance(&half_past_six(Counters {
        on_time_arrivals: 2.0,
        skipped_events: 1.0,
        ..Counters::default()
    }));
    // 2 events, 15 minutes: 100 * exp(-0.1732 * 15 / 2) = 27.2
    assert_eq!(
        summary.score,
        Score::Scored {
            percent: 27.0,
            rating: "Terrible".to_owned()
        }
    );
    assert_eq!(
        summary.summary.headline.first(),
        Some(&part("Score 27%", None))
    );
    assert_eq!(
        incident(&summary, "Skipped timetable events"),
        Some((1.0, IncidentUnit::Count))
    );
    assert_eq!(summary.summary.incident_count, 0.0);
}

#[test]
fn shows_whole_minutes_of_random_delay_which_the_score_leaves_out() {
    let summary = summarise_performance(&half_past_six(Counters {
        late_deps: 1.0,
        tot_late_dep_mins: 4.0,
        random_delay_mins: 4.5,
        ..Counters::default()
    }));
    assert!(matches!(
        summary.score,
        Score::Scored { percent: 100.0, .. }
    ));
    assert_eq!(
        incident(&summary, "Random delays"),
        Some((4.0, IncidentUnit::Minutes))
    );
}

#[test]
fn counts_train_failures_and_passes_on_the_hours_between_them() {
    let view = half_past_six(Counters {
        train_failures: 2.0,
        ..Counters::default()
    });
    let summary = summarise_performance(&SimView {
        disruptions: DisruptionsView {
            train_failure_hours: 24.0,
            ..view.disruptions.clone()
        },
        ..view
    });
    assert_eq!(summary.train_failure_hours, 24.0);
    assert_eq!(
        incident(&summary, "Train failures"),
        Some((2.0, IncidentUnit::Count))
    );
    assert_eq!(summary.summary.incident_count, 0.0);
}

#[test]
fn reports_unreached_locations_with_their_average_lateness() {
    let summary = summarise_performance(&SimView {
        scoring: ScoringBasis {
            // booked 06:20 and 06:25
            unreached: Unreached {
                count: 2.0,
                booked_sum: 2.0 * 6.0 * 3600.0 + 45.0 * 60.0,
            },
            ..ScoringBasis::default()
        },
        ..half_past_six(Counters::default())
    });
    assert_eq!(
        summary.unreached,
        Some(UnreachedSummary {
            count: 2.0,
            average_late_mins: 7.5
        })
    );
    let rows = summary.total_rows();
    let row = rows
        .iter()
        .find(|row| row.label == "Locations trains failed to reach");
    assert_eq!(
        row.map(|row| row.value.as_str()),
        Some("2 (average 7.5 min late)")
    );
}

#[test]
fn shows_the_crossing_time_the_score_used_with_crossings_still_down() {
    let view = half_past_six(Counters::default());
    let summary = summarise_performance(&SimView {
        scoring: ScoringBasis {
            crossings_down_since: vec![view.time - 300.0],
            ..ScoringBasis::default()
        },
        ..view
    });
    assert_eq!(
        incident(&summary, "Excess crossing-down time"),
        Some((2.0, IncidentUnit::Minutes))
    );
}

#[test]
fn lays_out_the_totals_with_their_tones() {
    let summary = summarise_performance(&half_past_six(Counters {
        spads: 1.0,
        ..Counters::default()
    }));
    let rows = summary.total_rows();
    let tone = |label| {
        rows.iter()
            .find(|row| row.label == label)
            .map(|row| (row.value.as_str(), row.severity, row.muted))
    };
    assert_eq!(tone("SPADs"), Some(("1", ERROR, false)));
    assert_eq!(tone("Missed stops"), Some(("0", None, true)));
    assert_eq!(tone("Maximum lateness"), Some(("0 minutes", None, false)));
    assert_eq!(tone("Mean hours between train failures"), None);
}
