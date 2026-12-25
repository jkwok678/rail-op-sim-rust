//! What the app and the engine's thread say to each other.

use std::sync::Arc;

use indexmap::IndexMap;
use rail_core::map::RailMap;
use rail_core::timetable::Timetable;
use rail_sim::snapshot::EngineSnapshot;
use rail_sim::types::{CommandResult, LogLine, SimCommand, TrainId, TrainTimetableRow};
use rail_sim::view_types::SimView;

/// Pairs an answer with what it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestId(pub u64);

/// What a session is played on.
#[derive(Clone)]
pub struct SessionSource {
    pub map: Arc<RailMap>,
    pub timetable: Arc<Timetable>,
    /// why: resumes a saved session instead of starting the timetable over.
    pub snapshot: Option<Arc<EngineSnapshot>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ToEngine {
    Command {
        id: RequestId,
        command: SimCommand,
    },
    /// Answered by the snapshot, if there is a new one, and then a result.
    RequestSnapshot {
        id: RequestId,
    },
    RequestLog {
        id: RequestId,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum FromEngine {
    Ready,
    /// Sent ahead of the view, so its trains already have their rows.
    Timetables(IndexMap<TrainId, Vec<TrainTimetableRow>>),
    /// why: the whole view, as handing over an `Arc` copies nothing.
    View(Arc<SimView>),
    Log(Vec<LogLine>),
    CommandResult {
        id: RequestId,
        result: CommandResult,
    },
    FullLog {
        id: RequestId,
        lines: Vec<LogLine>,
        /// why: true when the session was resumed without its first lines.
        cut: bool,
    },
    Snapshot(Arc<EngineSnapshot>),
    /// The end of the session: nothing more is answered.
    Error(String),
}
