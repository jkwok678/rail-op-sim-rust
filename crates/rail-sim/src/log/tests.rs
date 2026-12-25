use super::*;

const BOOKED: SimTime = 21_600.0;

fn timed(kind: TimedKind, late_s: f64) -> (Counters, LogLine) {
    let mut counters = Counters::default();
    let mut log = PerformanceLog::new();
    let time = BOOKED + late_s;
    log.timed(
        &mut counters,
        time,
        BOOKED,
        "1A01 ran",
        kind,
        LineMark::None,
    );
    (counters, log.lines.remove(0))
}

#[test]
fn lateness_is_in_whole_minutes_towards_none() {
    for (late_s, text) in [
        (0.0, "06:00:00: 1A01 ran on time"),
        (59.0, "06:00:59: 1A01 ran on time"),
        (-59.0, "05:59:01: 1A01 ran on time"),
        (60.0, "06:01:00: 1A01 ran 1 minute late"),
        (150.0, "06:02:30: 1A01 ran 2 minutes late"),
        (-60.0, "05:59:00: 1A01 ran 1 minute early"),
    ] {
        assert_eq!(timed(TimedKind::Arrival, late_s).1.text, text);
    }
}

#[test]
fn each_kind_counts_in_its_own_place() {
    let late = Counters {
        late_exits: 1.0,
        tot_late_exit_mins: 2.0,
        ..Counters::default()
    };
    assert_eq!(timed(TimedKind::Exit, 120.0).0, late);
    let early = Counters {
        early_passes: 1.0,
        tot_early_pass_mins: 2.0,
        ..Counters::default()
    };
    assert_eq!(timed(TimedKind::Pass, -120.0).0, early);
    let on_time = Counters {
        on_time_arrivals: 1.0,
        ..Counters::default()
    };
    assert_eq!(timed(TimedKind::Arrival, 0.0).0, on_time);
}

#[test]
fn an_early_departure_counts_as_on_time() {
    let on_time = Counters {
        on_time_deps: 1.0,
        ..Counters::default()
    };
    assert_eq!(timed(TimedKind::Departure, -120.0).0, on_time);
}

#[test]
fn a_marked_line_is_shown_on_screen_without_its_level() {
    let mut log = PerformanceLog::new();
    for mark in [LineMark::None, LineMark::Warning, LineMark::Reminder] {
        log.info(BOOKED, "text", mark);
    }
    log.warning(BOOKED, "text");
    log.warning_on_screen(BOOKED, "text");
    log.error(BOOKED, "text");
    log.error_on_screen(BOOKED, "text");
    let shown = Some("06:00:00: text");
    let expected = [
        (LogLevel::Info, "06:00:00: text", None),
        (LogLevel::Warning, "06:00:00 WARNING: text", shown),
        (LogLevel::Info, "06:00:00 REMINDER: text", shown),
        (LogLevel::Warning, "06:00:00 WARNING: text", None),
        (LogLevel::Warning, "06:00:00 WARNING: text", shown),
        (LogLevel::Error, "06:00:00 ERROR: text", None),
        (LogLevel::Error, "06:00:00 ERROR: text", shown),
    ];
    let found: Vec<_> = log
        .lines
        .iter()
        .map(|l| (l.level, l.text.as_str(), l.screen.as_deref()))
        .collect();
    assert_eq!(found, expected);
}
