//! Short ways to run a session, order it about and read it back.

use rail_core::map::RailMap;
use rail_core::timetable::{Cell, Service, Timetable};

use super::{Session, cell, line, name_cells, session, session_with, timetable};
use crate::chances::{ByLevel, Chances};
use crate::disruptions::DisruptionLevel;
use crate::engine::EngineOptions;
use crate::graph::{NodeId, node_at};
use crate::snapshot::{EngineSnapshot, parse_engine_snapshot};
use crate::types::{CommandResult, Failure, LogLine, RouteKind, SimCommand, TrainId};

/// A `line` with the named cells labelled.
pub(crate) fn named_line(tokens: &str, names: &[(&[i32], &str)]) -> RailMap {
    let mut map = line(tokens);
    for (gxs, name) in names {
        name_cells(&mut map, gxs, 0, name);
    }
    map
}

/// A session of these services, run for some seconds.
pub(crate) fn run_for(map: &RailMap, services: Vec<Service>, seconds: f64) -> Session {
    let mut s = session_with(map, timetable(services));
    s.order(SimCommand::Run);
    s.advance(seconds);
    s
}

pub(crate) fn running(map: &RailMap) -> Session {
    let mut s = session(map);
    s.handle(SimCommand::Run);
    s
}

pub(crate) fn running_with(map: &RailMap, services: Vec<Service>) -> Session {
    let mut s = session_with(map, timetable(services));
    s.handle(SimCommand::Run);
    s
}

/// A session run for `seconds`, and all it logged.
pub(crate) fn run_log(
    map: &RailMap,
    services: Vec<Service>,
    seconds: f64,
) -> (Session, Vec<String>) {
    let mut s = running_with(map, services);
    s.advance(seconds);
    let log = s.log_texts();
    (s, log)
}

/// The lines with `text` in them.
pub(crate) fn saying<'a>(log: &'a [String], text: &str) -> Vec<&'a str> {
    let lines = log.iter().map(String::as_str);
    lines.filter(|line| line.contains(text)).collect()
}

/// The headcodes on the railway, in order.
pub(crate) fn headcodes(s: &Session) -> Vec<&str> {
    let mut found: Vec<&str> = s.state().trains.iter().map(|t| &*t.headcode).collect();
    found.sort();
    found
}

pub(crate) fn find_train(s: &Session, headcode: &str) -> Option<TrainId> {
    let mut trains = s.state().trains.iter();
    trains.find(|t| t.headcode == headcode).map(|t| t.id)
}

/// The column of the cell a train's front is in.
pub(crate) fn front_of(s: &Session, headcode: &str) -> i32 {
    s.front_cell(s.headed(headcode)).gx
}

pub(crate) fn try_route(s: &mut Session, from: i32, to: i32, kind: RouteKind) -> CommandResult {
    s.handle(SimCommand::SetRoute {
        from: cell(from, 0),
        to: cell(to, 0),
        kind,
        via: Vec::new(),
    })
}

impl Session {
    /// A command that must go ahead and has nothing to say.
    #[track_caller]
    pub fn order(&mut self, command: SimCommand) {
        assert_eq!(self.handle(command), CommandResult::done());
    }

    #[track_caller]
    pub fn refused(&mut self, command: SimCommand, why: &str) {
        assert_eq!(self.handle(command), CommandResult::refused(why));
    }

    /// Between two cells on row 0.
    #[track_caller]
    pub fn set_route(&mut self, from: i32, to: i32, kind: RouteKind) {
        self.order(SimCommand::SetRoute {
            from: cell(from, 0),
            to: cell(to, 0),
            kind,
            via: Vec::new(),
        });
    }

    #[track_caller]
    pub fn take_control(&mut self, train_id: TrainId) {
        self.order(SimCommand::TakeControl { train_id });
    }

    /// The train on the railway with this headcode.
    #[track_caller]
    pub fn headed(&self, headcode: &str) -> TrainId {
        let mut trains = self.state().trains.iter();
        trains.find(|train| train.headcode == headcode).unwrap().id
    }

    pub fn log_texts(&mut self) -> Vec<String> {
        self.drain_log().into_iter().map(|line| line.text).collect()
    }
}

/// The lines shown over the map, as they read there.
pub(crate) fn on_screen(lines: &[LogLine]) -> Vec<&str> {
    lines.iter().filter_map(|l| l.screen.as_deref()).collect()
}

/// A preferred route along row 0.
pub(crate) fn route_to(from: i32, to: i32) -> SimCommand {
    SimCommand::SetRoute {
        from: cell(from, 0),
        to: cell(to, 0),
        kind: RouteKind::Preferred,
        via: Vec::new(),
    }
}

/// why: one in one always fails, and one in `NEVER` does not, so no test rests on a lucky seed.
pub(crate) const NEVER: f64 = 1e15;

pub(crate) const fn always(one_in: f64) -> ByLevel {
    ByLevel {
        minor: one_in,
        moderate: one_in,
        major: one_in,
    }
}

/// A session with failures at major.
pub(crate) fn failing_session(
    map: &RailMap,
    timetable: Timetable,
    chances: Chances,
    seed: u32,
) -> Session {
    let mut s = Session::new(EngineOptions {
        seed,
        chances,
        ..EngineOptions::new(map, timetable)
    });
    let mode = DisruptionLevel::Major;
    assert!(s.handle(SimCommand::SetFailureMode { mode }).ok);
    s
}

/// What a save file of the session holds, read back.
pub(crate) fn saved(s: &Session) -> EngineSnapshot {
    let text = serde_json::to_string(&s.snapshot()).unwrap();
    parse_engine_snapshot(&mut serde_json::Deserializer::from_str(&text)).unwrap()
}

pub(crate) fn node_on(s: &Session, at: Cell) -> NodeId {
    node_at(s.graph(), at).unwrap()
}

pub(crate) fn failed_cells(s: &Session) -> Vec<Cell> {
    let failures = s.state().failures.iter();
    failures.map(|f| s.graph()[f.node].cell).collect()
}

pub(crate) fn break_at(s: &mut Session, at: Cell, minutes: f64) {
    let node = node_on(s, at);
    let state = s.state_mut();
    state.failures.push(Failure {
        node,
        failed_at: state.time,
        repair_at: state.time + minutes * 60.0,
    });
}

pub(crate) fn close_all(s: &mut Session) {
    let ids: Vec<i64> = s.state().messages.iter().map(|m| m.id).collect();
    for id in ids {
        assert!(s.handle(SimCommand::Acknowledge { id }).ok);
    }
}

pub(crate) fn message_texts(s: &Session) -> Vec<&str> {
    s.state().messages.iter().map(|m| m.text.as_str()).collect()
}

pub(crate) fn last_line(s: &mut Session) -> LogLine {
    s.drain_log().pop().unwrap()
}

/// A refusal that a message box has already told.
pub(crate) fn announced(message: &str) -> CommandResult {
    CommandResult {
        announced: true,
        ..CommandResult::refused(message)
    }
}

/// Whether two numbers agree to six decimal places.
pub(crate) fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-7
}
