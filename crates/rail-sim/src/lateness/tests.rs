use super::*;
use crate::types::LogLevel;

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

fn latest(mins: f64, line: &str) -> MaxLateness {
    MaxLateness {
        mins,
        line: Some(line.to_owned()),
    }
}

fn scan(texts: &[&str]) -> MaxLateness {
    let mut found = MaxLateness::default();
    scan_max_lateness(&mut found, &lines(texts));
    found
}

#[test]
fn keeps_the_latest_running_line_and_the_first_of_a_tie() {
    let found = scan(&[
        "06:05:40: 2F46 arrived at Old Street 4 minutes late",
        "06:07:40: 2F47 arrived at Old Street 12 minutes late",
        "06:09:40: 2F48 arrived at Old Street 12 minutes late",
        "06:11:40: 2F49 arrived at Old Street 9 minutes late",
    ]);
    let line = "06:07:40: 2F47 arrived at Old Street 12 minutes late";
    assert_eq!(found, latest(12.0, line));
}

#[test]
fn takes_one_minute_late_only_while_there_is_nothing_later() {
    let one = "06:05:40: 2F46 passed Old Street 1 minute late";
    let another = "06:06:40: 2F47 passed Old Street 1 minute late";
    assert_eq!(scan(&[one, another]), latest(1.0, one));
}

#[test]
fn ignores_early_on_time_and_other_lines() {
    let found = scan(&[
        "06:05:40: 2F46 arrived at Old Street on time",
        "06:05:40: 2F46 arrived at Old Street 30 minutes early",
        "06:05:40 ERROR: 2F46 missed its stop at Old Street",
        "06:05:40: 2F46 is some minutes late",
        "5 minutes late",
        "1 minute late",
    ]);
    assert_eq!(found, MaxLateness::default());
}

#[test]
fn carries_on_from_what_it_has_found_as_the_log_grows() {
    let all = lines(&[
        "06:05:40: 2F46 arrived at Old Street 4 minutes late",
        "06:07:40: 2F47 arrived at Old Street 12 minutes late",
    ]);
    let mut tracker = MaxLatenessTracker::new(latest(3.0, "carried"));
    assert_eq!(tracker.update(&[]), &latest(3.0, "carried"));
    assert_eq!(tracker.update(&all[..1]).mins, 4.0);
    assert_eq!(tracker.update(&all).mins, 12.0);
    assert_eq!(tracker.update(&all), &latest(12.0, &all[1].text));
}
