use super::*;

#[test]
fn accepts_only_the_offered_speeds() {
    for speed in [1.0, 0.25, 0.125, 0.0625] {
        assert!(clock_speed_log_text(speed).is_some());
    }
    assert_eq!(clock_speed_log_text(3.0), None);
}

#[test]
fn steps_through_the_speeds_and_stops_at_the_ends() {
    use SpeedStep::{Faster, Slower};
    for (from, step, to) in [
        (1.0, Faster, 2.0),
        (1.0, Slower, 0.5),
        (16.0, Faster, 16.0),
        (0.25, Slower, 0.125),
        (0.125, Slower, 0.0625),
        (0.0625, Slower, 0.0625),
    ] {
        assert_eq!(step_speed(from, step), to);
    }
}

#[test]
fn words_each_speed_as_railos_does() {
    for (speed, text) in [
        (0.0625, "one sixteenth normal"),
        (0.125, "one eighth normal"),
        (0.25, "quarter normal"),
        (0.5, "half normal"),
        (1.0, "normal"),
        (2.0, "twice normal"),
        (4.0, "four times normal"),
        (8.0, "eight times normal"),
        (16.0, "sixteen times normal"),
    ] {
        let expected = format!("Timetable clock speed changed to {text}");
        assert_eq!(clock_speed_log_text(speed), Some(expected.as_str()));
    }
}

#[test]
fn words_a_jump_in_hours_and_minutes() {
    for (minutes, text) in [(1.0, "1m"), (60.0, "1h"), (130.0, "2h 10m")] {
        let expected = format!("Timetable clock incremented by {text}");
        assert_eq!(clock_jump_log_text(minutes), expected);
    }
}

#[test]
fn a_jump_is_a_whole_number_of_minutes_forward() {
    assert!(is_jump_minutes(1.0));
    for minutes in [
        0.0,
        -1.0,
        1.5,
        f64::NAN,
        f64::INFINITY,
        9_007_199_254_740_992.0,
    ] {
        assert!(!is_jump_minutes(minutes), "{minutes}");
    }
}
