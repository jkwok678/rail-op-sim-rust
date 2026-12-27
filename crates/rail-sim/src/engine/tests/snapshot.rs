use rail_core::map::RailMap;

use crate::engine::{Engine, EngineOptions};
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{Session, line, service, t, timetable};
use crate::snapshot::{
    EngineSnapshot, InvalidSnapshotError, SNAPSHOT_LOG_LIMIT, parse_engine_snapshot,
};
use crate::types::{LogLevel, LogLine, RunState, SimCommand};

fn railway() -> RailMap {
    named_line("X-P-P-X", &[(&[2], "Ashfield"), (&[4], "Barton")])
}

fn options(map: &RailMap, snapshot: Option<EngineSnapshot>) -> EngineOptions<'_> {
    let actions = vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:01", "06:02"),
        stop("Barton", "06:03", "06:04"),
        finish_exit("06:05", 6),
    ];
    let services = timetable(vec![service("1A01", actions)]);
    EngineOptions {
        snapshot,
        ..EngineOptions::new(map, services)
    }
}

fn fresh() -> Session {
    Session::new(options(&railway(), None))
}

fn started() -> Session {
    let mut s = fresh();
    s.handle(SimCommand::Run);
    s
}

fn resumed(snapshot: EngineSnapshot) -> Session {
    Session::new(options(&railway(), Some(snapshot)))
}

#[test]
fn a_session_resumes_paused_at_the_same_time_with_its_train_and_log() {
    let mut first = started();
    first.advance(90.0);
    let written = serde_json::to_string(&first.snapshot()).unwrap();
    let mut reader = serde_json::Deserializer::from_str(&written);
    let mut second = resumed(parse_engine_snapshot(&mut reader).unwrap());
    assert_eq!(second.state().time, first.state().time);
    assert_eq!(second.state().run, RunState::Paused);
    assert_eq!(second.state().trains.len(), 1);
    assert_eq!(second.state().trains, first.state().trains);
    assert_eq!(second.drain_log(), first.drain_log());
}

#[test]
fn a_resumed_session_ends_as_an_uninterrupted_one() {
    let mut straight = started();
    straight.advance(90.0);
    let mut second = resumed(straight.snapshot());
    straight.advance(600.0);
    second.handle(SimCommand::Run);
    second.advance(600.0);
    assert_eq!(second.state().counters, straight.state().counters);
    assert_eq!(second.state().runs, straight.state().runs);
    assert_eq!(second.drain_log(), straight.drain_log());
}

#[test]
fn a_part_step_of_time_is_kept() {
    let mut straight = started();
    straight.advance(0.05);
    let mut second = resumed(straight.snapshot());
    second.handle(SimCommand::Run);
    straight.advance(0.05);
    second.advance(0.05);
    assert!(straight.state().time > t("06:00"));
    assert_eq!(second.state().time, straight.state().time);
}

#[test]
fn a_snapshot_is_a_copy() {
    let mut s = started();
    let snapshot = s.snapshot();
    s.advance(60.0);
    assert_eq!(snapshot.state.time, t("06:00"));
}

fn with_lines(count: usize, log_cut: bool) -> Session {
    let line = |i: usize| LogLine {
        time: i as f64,
        level: LogLevel::Info,
        text: format!("line {i}"),
        screen: None,
    };
    resumed(EngineSnapshot {
        log: (0..count).map(line).collect(),
        log_cut,
        ..fresh().snapshot()
    })
}

#[test]
fn the_full_log_holds_the_lines_a_snapshot_drops() {
    let s = with_lines(SNAPSHOT_LOG_LIMIT + 5, false);
    assert_eq!(s.full_log().lines.len(), SNAPSHOT_LOG_LIMIT + 5);
    assert!(!s.full_log().cut);
    let kept = s.snapshot();
    assert!(kept.log_cut);
    assert_eq!(kept.log.len(), SNAPSHOT_LOG_LIMIT);
    let newest = format!("line {}", SNAPSHOT_LOG_LIMIT + 4);
    assert_eq!(kept.log.last().unwrap().text, newest);
}

#[test]
fn the_full_log_is_cut_after_a_resume_from_a_cut_snapshot() {
    let s = with_lines(10, true);
    assert!(s.full_log().cut);
    assert_eq!(s.full_log().lines.len(), 10);
    assert!(s.snapshot().log_cut);
}

#[test]
fn the_full_log_is_not_cut_while_every_line_is_there() {
    let mut s = started();
    s.advance(90.0);
    assert!(!s.snapshot().log_cut);
    assert!(!s.full_log().cut);
    let drained = s.drain_log();
    assert!(!drained.is_empty());
    assert_eq!(s.full_log().lines, drained);
}

#[test]
fn a_snapshot_of_another_railway_is_refused() {
    let other = line("X-P-P-P-P-X");
    let refused = Engine::new(options(&other, Some(fresh().snapshot()))).err();
    assert_eq!(refused, Some(InvalidSnapshotError::DifferentRailway));
}

#[test]
fn drops_calling_on_allowed_from_an_older_saved_train() {
    let mut first = started();
    first.advance(90.0);
    let mut saved = serde_json::to_value(first.snapshot()).unwrap();
    saved["state"]["trains"][0]["callingOnAllowed"] = serde_json::Value::Bool(true);
    let parsed = parse_engine_snapshot(saved).unwrap();
    let roundtrip = serde_json::to_value(&parsed).unwrap();
    assert!(
        roundtrip["state"]["trains"][0]
            .as_object()
            .unwrap()
            .get("callingOnAllowed")
            .is_none()
    );
    let resumed = resumed(parsed);
    assert_eq!(resumed.state().trains.len(), 1);
}
