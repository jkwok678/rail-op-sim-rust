use super::*;
use crate::context::testing::Bench;

fn told(text: &str) -> Announcement {
    Announcement {
        level: LogLevel::Warning,
        text: text.to_owned(),
        screen: None,
        message: None,
    }
}

#[test]
fn a_second_click_does_not_close_the_next() {
    let mut bench = Bench::new("X--X");
    assert!(!is_held(&bench.state));
    announce(&mut bench.state, &mut bench.log, told("First"));
    announce(&mut bench.state, &mut bench.log, told("Second"));
    assert!(is_held(&bench.state));
    assert_eq!(acknowledge(&mut bench.state, 1), CommandResult::done());
    assert!(!acknowledge(&mut bench.state, 1).ok);
    assert_eq!(bench.message_texts(), ["Second"]);
    assert_eq!(bench.state.next_message_id, 3);
}

#[test]
fn may_be_worded_differently_in_the_log_and_on_screen() {
    let mut bench = Bench::new("X--X");
    let announcement = Announcement {
        level: LogLevel::Info,
        text: "long".to_owned(),
        screen: Some("short".to_owned()),
        message: Some("box".to_owned()),
    };
    announce(&mut bench.state, &mut bench.log, announcement);
    let [line] = bench.log.lines.as_slice() else {
        panic!("not one line");
    };
    assert_eq!(line.level, LogLevel::Info);
    assert_eq!(line.text, "06:00:00: long");
    assert_eq!(line.screen.as_deref(), Some("06:00:00: short"));
    assert_eq!(bench.message_texts(), ["box"]);
}
