use super::*;

#[test]
fn stamps_day_first_with_two_digits() {
    let at = FileTime {
        year: 2026,
        month: 12,
        day: 5,
        hour: 9,
        minute: 4,
        second: 7,
    };
    assert_eq!(file_stamp(&at), "05-12-2026 09.04.07");
}

#[test]
fn replaces_what_windows_refuses() {
    assert_eq!(file_safe("AM/PM: 1?"), "AM-PM- 1-");
    assert_eq!(file_safe("a\\b*c\"d<e>f|g\th"), "a-b-c-d-e-f-g-h");
    assert_eq!(file_safe("  Lea Valley . . "), "Lea Valley");
    assert_eq!(file_safe(" ... "), "");
}

#[test]
fn keeps_clear_of_device_names() {
    assert_eq!(file_safe("con"), "con-");
    assert_eq!(file_safe("NUL.txt"), "NUL-.txt");
    assert_eq!(file_safe("Com1"), "Com1-");
    assert_eq!(file_safe("lpt¹"), "lpt¹-");
    assert_eq!(file_safe("Console"), "Console");
    assert_eq!(file_safe("COM10"), "COM10");
}
