use rail_sim::types::{Counters, LogLevel, LogLine, MaxLateness, ScoringBasis, Unreached};
use rail_sim::view_types::{DisruptionsView, SimView};

use super::*;
use crate::test_fixtures::sim_view;

fn at(h: f64, m: f64) -> f64 {
    h * 3600.0 + m * 60.0
}

fn lines(texts: &[&str]) -> Vec<LogLine> {
    texts
        .iter()
        .map(|text| LogLine {
            time: 0.0,
            level: LogLevel::Info,
            text: (*text).to_owned(),
            screen: None,
        })
        .collect()
}

const TITLE: Option<&str> = Some("Morning peak");

fn text_with(view: &SimView, lines: &[LogLine], cut: bool, title: Option<&str>) -> String {
    performance_log_text(PerformanceLogInput {
        lines,
        cut,
        timetable_title: title,
        start_time: at(6.0, 0.0),
        view,
    })
}

fn text_of(view: &SimView) -> String {
    text_with(view, &[], false, TITLE)
}

fn with_counters(counters: Counters) -> SimView {
    SimView {
        time: at(6.0, 30.0),
        counters,
        ..sim_view()
    }
}

#[test]
fn writes_the_log_then_the_summary_score_and_rating_as_railos_does() {
    let view = SimView {
        scoring: ScoringBasis {
            max_lateness: MaxLateness {
                mins: 4.0,
                line: Some("06:12:00: 1A01 arrived at Ashfield 4 minutes late".to_owned()),
            },
            ..ScoringBasis::default()
        },
        ..with_counters(Counters {
            on_time_arrivals: 3.0,
            late_arrivals: 2.0,
            tot_late_arr_mins: 5.0,
            early_arrivals: 1.0,
            tot_early_arr_mins: 2.0,
            on_time_passes: 1.0,
            on_time_deps: 4.0,
            late_deps: 1.0,
            tot_late_dep_mins: 1.0,
            on_time_exits: 1.0,
            missed_stops: 1.0,
            ..Counters::default()
        })
    };
    let log = lines(&[
        "06:00:00: 1A01 created at Ashfield",
        "06:12:00: 1A01 arrived at Ashfield 4 minutes late",
    ]);
    let expected = [
        "Performance Log:",
        "Timetable: Morning peak",
        "Start Time: 06:00",
        "06:00:00: 1A01 created at Ashfield",
        "06:12:00: 1A01 arrived at Ashfield 4 minutes late",
        "",
        "",
        STARS,
        "",
        "Performance summary:",
        "3 on-time arrivals",
        "2 late arrivals (average 2.5 min)",
        "1 early arrival (2.0 min)",
        "1 on-time pass",
        "0 late passes",
        "0 early passes",
        "1 on-time exit",
        "0 late exits",
        "0 early exits",
        "4 on-time departures",
        "1 late departure (1.0 min)",
        "Maximum lateness 4 minutes  (06:12:00: 1A01 arrived at Ashfield 4 minutes late)",
        "1 missed stop",
        "0 other missed events",
        "0 skipped timetable events",
        "0 unexpected train exits",
        "0 incorrect train exits",
        "0 train failures",
        "0 SPAD risks",
        "0 SPADs",
        "0 derailments",
        "0 crashed trains",
        "",
        STARS,
        "",
        "Overall score: 21%",
        "Overall rating: Terrible",
        "",
        STARS,
    ]
    .join("\n");
    assert_eq!(text_with(&view, &log, false, TITLE), expected);
}

#[test]
fn words_one_minute_none_and_several_as_railos_does() {
    let text = |mins, line: Option<&str>| {
        text_of(&SimView {
            scoring: ScoringBasis {
                max_lateness: MaxLateness {
                    mins,
                    line: line.map(str::to_owned),
                },
                ..ScoringBasis::default()
            },
            ..sim_view()
        })
    };
    assert!(text(1.0, Some("x")).contains("\nMaximum lateness 1 minute (x)\n"));
    assert!(text(0.0, None).contains("\nMaximum lateness 0 minutes\n"));
    assert!(text(2.0, Some("x")).contains("\nMaximum lateness 2 minutes  (x)\n"));
}

#[test]
fn adds_the_excess_crossing_time_and_the_locations_not_reached() {
    let view = SimView {
        scoring: ScoringBasis {
            unreached: Unreached {
                count: 2.0,
                booked_sum: at(6.0, 0.0) + at(6.0, 10.0),
            },
            ..ScoringBasis::default()
        },
        ..with_counters(Counters {
            on_time_arrivals: 1.0,
            excess_lc_down_mins: 2.5,
            ..Counters::default()
        })
    };
    let text = text_of(&view);
    assert!(
        text.contains("2.5 excess minutes of level crossing barrier down time\n0 missed stops")
    );
    // 30 and 20 minutes late
    assert!(text.contains(
        "2 locations that trains failed to reach (average lateness 25.0 min)\n0 SPAD risks"
    ));
}

#[test]
fn gives_the_whole_minutes_lost_to_random_delays() {
    let text = |random_delay_mins| {
        text_of(&with_counters(Counters {
            random_delay_mins,
            ..Counters::default()
        }))
    };
    assert!(text(4.9).contains(
        "\n4 minutes lost due to random delays when stopped at locations\n0 missed stops"
    ));
    assert!(!text(0.9).contains("random delays"));
}

#[test]
fn counts_train_failures_and_excuses_a_poor_rating() {
    let text = |train_failures, train_failure_hours| {
        let view = with_counters(Counters {
            on_time_arrivals: 1.0,
            tot_late_arr_mins: 4.0,
            train_failures,
            ..Counters::default()
        });
        text_of(&SimView {
            disruptions: DisruptionsView {
                train_failure_hours,
                ..view.disruptions.clone()
            },
            ..view
        })
    };
    assert!(
        text(1.0, 1.0)
            .contains("\n1 train failure\n1 hour mean time between train failures\n0 SPAD risks")
    );
    assert!(text(1.0, 1.0).contains(
        "\nOverall score: 50%\nOverall rating: Poor, though the failure would account for some poor performance\n"
    ));
    assert!(
        text(2.0, 24.0).contains("\n2 train failures\n24 hours mean time between train failures\n")
    );
    assert!(text(0.0, 0.0).contains("\n0 train failures\n0 SPAD risks"));
}

#[test]
fn says_there_is_no_score_when_nothing_was_timed() {
    let text = text_of(&sim_view());
    assert!(text.contains(&format!(
        "\n{STARS}\n\nThere were no timetabled departures, arrivals or exits so there is insufficient information to provide a performance score or rating\n\n{STARS}"
    )));
    assert!(!text.contains("Overall score"));
}

#[test]
fn says_earlier_lines_are_missing_only_when_the_log_was_cut() {
    let view = sim_view();
    let log = lines(&["06:00:00: 1A01 created at Ashfield"]);
    let cut = text_with(&view, &log, true, TITLE);
    assert_eq!(
        cut.split('\n').take(5).collect::<Vec<_>>(),
        [
            "Performance Log:",
            "Timetable: Morning peak",
            "Start Time: 06:00",
            "Earlier lines of the log are not in this file.",
            "06:00:00: 1A01 created at Ashfield",
        ]
    );
    assert!(!text_of(&view).contains("Earlier lines"));
}

#[test]
fn leaves_out_the_timetable_line_when_it_has_no_title() {
    let view = sim_view();
    let text = text_with(&view, &[], false, None);
    assert_eq!(
        text.split('\n').take(2).collect::<Vec<_>>(),
        ["Performance Log:", "Start Time: 06:00"]
    );
}

#[test]
fn gives_the_score_a_spad_or_a_crash_sets() {
    let spad = text_of(&with_counters(Counters {
        spads: 1.0,
        ..Counters::default()
    }));
    assert!(spad.contains("1 SPAD\n"));
    assert!(
        spad.contains("Overall score: 5%\nOverall rating: Disastrous - potential loss of life")
    );
    let crash = text_of(&with_counters(Counters {
        crashed_trains: 2.0,
        ..Counters::default()
    }));
    assert!(crash.contains("2 crashed trains\n"));
    assert!(crash.contains("Overall score: 0%\nOverall rating: Catastrophic - loss of life"));
}

#[test]
fn names_the_file_as_railos_does() {
    let when = FileTime {
        year: 2026,
        month: 12,
        day: 5,
        hour: 9,
        minute: 4,
        second: 7,
    };
    assert_eq!(
        performance_log_file_name(&when, Some("Morning peak")),
        "Log 05-12-2026 09.04.07; Morning peak.txt"
    );
    assert_eq!(
        performance_log_file_name(&when, None),
        "Log 05-12-2026 09.04.07.txt"
    );
    assert_eq!(
        performance_log_file_name(&when, Some("AM/PM: 1?")),
        "Log 05-12-2026 09.04.07; AM-PM- 1-.txt"
    );
}
