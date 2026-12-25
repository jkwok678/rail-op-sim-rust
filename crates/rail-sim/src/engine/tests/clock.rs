use crate::fixtures::{line, session};
use crate::types::{CommandResult, LogLevel, RunState, SimCommand};

#[test]
fn holds_the_clock_in_prestart_and_runs_it_once_started() {
    let mut s = session(&line("X--X"));
    let start = s.state().time;
    s.advance(10.0);
    assert_eq!(s.state().time, start);
    assert_eq!(s.handle(SimCommand::Run), CommandResult::done());
    s.advance(10.0);
    assert!((s.state().time - start - 10.0).abs() < 5e-7);
}

#[test]
fn pauses_and_refuses_to_pause_twice() {
    let mut s = session(&line("X--X"));
    assert!(!s.handle(SimCommand::Pause).ok);
    s.handle(SimCommand::Run);
    assert_eq!(s.handle(SimCommand::Pause), CommandResult::done());
    let at = s.state().time;
    s.advance(5.0);
    assert_eq!(s.state().time, at);
    assert_eq!(s.state().run, RunState::Paused);
    assert!(!s.handle(SimCommand::Pause).ok);
}

#[test]
fn accepts_only_the_listed_speeds() {
    let mut s = session(&line("X--X"));
    assert!(s.handle(SimCommand::SetSpeed { speed: 4.0 }).ok);
    assert!(!s.handle(SimCommand::SetSpeed { speed: 3.0 }).ok);
    assert_eq!(s.state().speed, 4.0);
}

#[test]
fn logs_each_speed_change_and_skips_unchanged_speeds() {
    let mut s = session(&line("X--X"));
    for (speed, words) in [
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
        let set = SimCommand::SetSpeed { speed };
        assert_eq!(s.handle(set), CommandResult::done());
        let lines = s.drain_log();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].level, LogLevel::Info);
        let text = format!("06:00:00: Timetable clock speed changed to {words}");
        assert_eq!(lines[0].text, text);
    }
    let again = SimCommand::SetSpeed { speed: 16.0 };
    assert_eq!(s.handle(again), CommandResult::done());
    assert_eq!(s.drain_log(), []);
}
