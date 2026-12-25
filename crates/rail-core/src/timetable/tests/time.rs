use super::*;

#[test]
fn reads_hours_and_minutes() {
    assert_eq!(t("00:00"), 0.0);
    assert_eq!(t("06:02"), 21_720.0);
    assert_eq!(t("23:59"), 86_340.0);
    assert_eq!(t("06:02:30"), 21_750.0);
    assert_eq!(t("6:02"), 21_720.0);
    assert_eq!(t("  07:15  "), 26_100.0);
}

#[test]
fn carries_hours_past_24_rather_than_wrapping_them() {
    assert_eq!(t("25:10"), 90_600.0);
    assert!(t("25:10") > t("23:50"));
}

#[test]
fn refuses_junk() {
    for text in [
        "nonsense",
        "06:60",
        "06:30:60",
        "6",
        "",
        "0",
        "06:",
        "1000:00",
        "06:5",
        "06:05:",
        "06:05:05:05",
        "+6:05",
        "-1:05",
    ] {
        assert_eq!(try_parse_sim_time(text), None, "{text}");
    }
    assert_eq!(
        parse_sim_time(" six ").unwrap_err().to_string(),
        "\" six \" is not a time — expected HH:MM or HH:MM:SS."
    );
}

#[test]
fn writes_a_time() {
    assert_eq!(format_sim_time(0.0, false), "00:00");
    assert_eq!(format_sim_time(21_720.0, false), "06:02");
    assert_eq!(format_sim_time(21_725.0, true), "06:02:05");
    assert_eq!(format_sim_time(90_600.0, false), "25:10");
    assert_eq!(format_sim_time(-60.0, false), "00:00");
    assert_eq!(format_sim_time(59.5, true), "00:01:00");
}

#[test]
fn a_wall_clock_wraps() {
    assert_eq!(format_wall_clock(90_600.0, false), "01:10");
    assert_eq!(format_wall_clock(SECONDS_PER_DAY, false), "00:00");
    assert_eq!(format_wall_clock(-600.0, false), "23:50");
    assert_eq!(format_wall_clock(90_605.0, true), "01:10:05");
}

#[test]
fn counts_days_from_0() {
    assert_eq!(day_offset(0.0), 0.0);
    assert_eq!(day_offset(t("23:50")), 0.0);
    assert_eq!(day_offset(SECONDS_PER_DAY), 1.0);
    assert_eq!(day_offset(t("25:10")), 1.0);
}

#[test]
fn writes_a_duration() {
    for (seconds, text) in [
        (45.0, "45s"),
        (0.0, "0s"),
        (240.0, "4m"),
        (245.0, "4m 5s"),
        (4320.0, "1h 12m"),
        (3600.0, "1h"),
        (3605.0, "1h"),
        (-10.0, "0s"),
    ] {
        assert_eq!(format_duration(seconds), text);
    }
}
