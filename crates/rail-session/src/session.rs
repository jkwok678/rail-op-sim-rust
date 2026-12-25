//! One session as the window holds it: the engine's latest view, the log and the signaller's gestures.

mod actions;
mod state;

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use rail_core::timetable::Cell;
use rail_sim::snapshot::EngineSnapshot;
use rail_sim::types::{
    CommandResult, LogLine, RouteKind, RunState, SimCommand, TrainId, TrainTimetableRow,
};
use rail_sim::view_types::SimView;

use crate::engine_thread::EngineLink;
use crate::file_stamp::FileTime;
use crate::messages::{FromEngine, RequestId, SessionSource, ToEngine};
use crate::operate_input::OperateInputState;
use crate::performance_log::{
    PerformanceLogInput, performance_log_file_name, performance_log_text,
};

/// why: oldest lines are dropped past this, so a long session stays light.
const LOG_LIMIT: usize = 2000;
/// why: RailOS keeps ten warning lines.
const WARNING_LIMIT: usize = 10;
const NOT_RUNNING: &str = "Nothing was saved. The simulation is not running.";

/// Starts an engine for a session. It is called again on a restart, when the
/// link it gave before is dropped, so each call should have its own channel back.
pub type Connect = Box<dyn Fn(SessionSource, u32) -> Box<dyn EngineLink>>;

/// Something a message from the engine asks of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Beep,
    SaveLog {
        file_name: String,
        text: String,
    },
    /// The request `refresh_snapshot` made is answered, so `snapshot` is the session as it is now.
    SnapshotReady(RequestId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Idle,
    Loading,
    Ready,
    Error,
}

/// why: a sequence number, so a list can key a line that has no id of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberedLogLine {
    pub seq: u64,
    pub line: LogLine,
}

/// why: the on-screen text of one line RailOS sends to its warning lines, keyed by the log line it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenWarning {
    pub seq: u64,
    pub text: String,
}

/// why: tracks a hover-triggered `run` until the engine refuses it or reports `running`, so a quick re-enter still re-pauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningResume {
    None,
    Sent,
    Acked,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainMenuState {
    pub train_id: TrainId,
    pub screen_x: f32,
    pub screen_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainDialogKind {
    SkipActions,
    BecomeNewService,
    SetActionReminder,
    SetReminder,
    RemoveTrain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainDialogState {
    pub kind: TrainDialogKind,
    pub train_id: TrainId,
}

/// why: a cancel refused for a train too close, which the signaller may send again as a lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockPrompt {
    pub at: Cell,
    /// why: the clock stops for the question, and only runs on after it if it was running before.
    pub clock_was_running: bool,
}

/// What to do with the answer to a request.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Follow {
    Quiet,
    /// The reply becomes the panel's notice.
    Say(Then),
    ResumeClock(u64),
    Snapshot,
    SaveLog(FileTime),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    Nothing,
    ForgetRouteStart,
    RememberRouteStart(Cell),
    OfferLock(Cell),
}

pub struct Session {
    pub status: SessionStatus,
    pub error: Option<String>,
    pub view: Option<Arc<SimView>>,
    pub log: Vec<NumberedLogLine>,
    /// why: oldest first and at most ten, so a removed or pushed-out line does not come back.
    pub warnings: Vec<ScreenWarning>,
    /// why: the warnings stopped the clock by being hovered, so leaving them is what starts it again.
    pub clock_held_by_warnings: bool,
    pub warning_resume: WarningResume,
    /// why: static per working, and only resent when that working changes.
    pub timetables: IndexMap<TrainId, Vec<TrainTimetableRow>>,
    pub route_kind: RouteKind,
    pub cancel_armed: bool,
    /// why: calling-on (§5.13) is a one-click mode, not a route kind.
    pub call_on_armed: bool,
    pub route_start: Option<Cell>,
    pub route_via: Vec<Cell>,
    pub train_menu: Option<TrainMenuState>,
    pub train_dialog: Option<TrainDialogState>,
    pub lock_prompt: Option<LockPrompt>,
    /// why: the last refusal stays up until the next action, so a miss is not silent.
    pub notice: Option<String>,
    pub show_summary: bool,
    pub show_log: bool,
    pub show_actions_due: bool,
    /// why: the latest state the engine sent, which autosave stores so a reload can resume the session.
    pub snapshot: Option<Arc<EngineSnapshot>>,

    source: SessionSource,
    seed: u32,
    connect: Rc<Connect>,
    link: Box<dyn EngineLink>,
    waiting: IndexMap<RequestId, Follow>,
    next_id: u64,
    /// why: once set, nothing more will be answered, so later commands are refused outright.
    failure: Option<String>,
    /// why: how many of the first log lines are the saved ones of a resumed session.
    replaying: usize,
    /// why: bumps when a hover hold is superseded or dropped, so an older resume reply cannot clear a newer one.
    warning_resume_seq: u64,
}

impl Session {
    /// Starts an engine on `source`, resuming its snapshot if it has one.
    pub fn open(source: SessionSource, seed: u32, connect: Connect) -> Self {
        Self::with(source, seed, Rc::new(connect))
    }

    /// Starts the timetable over on a new engine.
    pub fn restart(&mut self) {
        let source = SessionSource {
            snapshot: None,
            ..self.source.clone()
        };
        // why: a new seed, so a restart does not repeat the same random events.
        let seed = self.seed.wrapping_add(0x9e37_79b9);
        *self = Self::with(source, seed, Rc::clone(&self.connect));
    }

    fn with(source: SessionSource, seed: u32, connect: Rc<Connect>) -> Self {
        let link = connect(source.clone(), seed);
        Self {
            status: SessionStatus::Loading,
            error: None,
            view: None,
            log: Vec::new(),
            warnings: Vec::new(),
            clock_held_by_warnings: false,
            warning_resume: WarningResume::None,
            timetables: IndexMap::new(),
            route_kind: RouteKind::Preferred,
            cancel_armed: false,
            call_on_armed: false,
            route_start: None,
            route_via: Vec::new(),
            train_menu: None,
            train_dialog: None,
            lock_prompt: None,
            notice: None,
            show_summary: false,
            show_log: true,
            show_actions_due: true,
            // why: until the engine sends its own, the session being resumed is the one to keep saving.
            snapshot: source.snapshot.clone(),
            replaying: source.snapshot.as_ref().map_or(0, |s| s.log.len()),
            source,
            seed,
            connect,
            link,
            waiting: IndexMap::new(),
            next_id: 1,
            failure: None,
            warning_resume_seq: 0,
        }
    }

    /// The railway and timetable this session is played on.
    pub fn source(&self) -> &SessionSource {
        &self.source
    }

    /// What the click rules need to know.
    pub fn input_state(&self) -> OperateInputState<'_> {
        OperateInputState {
            route_kind: self.route_kind,
            cancel_armed: self.cancel_armed,
            call_on_armed: self.call_on_armed,
            route_start: self.route_start,
            route_via: &self.route_via,
        }
    }

    /// Takes in one message from the engine.
    pub fn receive(&mut self, message: FromEngine) -> Vec<Effect> {
        let mut effects = Vec::new();
        match message {
            FromEngine::Ready => self.status = SessionStatus::Ready,
            FromEngine::Timetables(rows) => self.timetables.extend(rows),
            FromEngine::View(view) => self.set_view(view),
            FromEngine::Log(mut lines) => {
                // why: a resumed engine sends the saved log again ahead of anything new, and none of it is news.
                let old = self.replaying.min(lines.len());
                self.replaying -= old;
                let fresh = lines.split_off(old);
                self.append_log(lines, true);
                if fresh.iter().any(|line| line.screen.is_some()) {
                    effects.push(Effect::Beep);
                }
                self.append_log(fresh, false);
            }
            FromEngine::CommandResult { id, result } => {
                if let Some(follow) = self.waiting.shift_remove(&id) {
                    self.settle(id, follow, &result, &mut effects);
                }
            }
            FromEngine::FullLog { id, lines, cut } => {
                if let Some(Follow::SaveLog(at)) = self.waiting.shift_remove(&id) {
                    effects.extend(self.log_file(at, &lines, cut));
                }
            }
            FromEngine::Snapshot(snapshot) => self.snapshot = Some(snapshot),
            FromEngine::Error(message) => self.fail(message, &mut effects),
        }
        effects
    }

    fn log_file(&self, at: FileTime, lines: &[LogLine], cut: bool) -> Option<Effect> {
        // why: the view as it is after the wait, so the summary matches the lines just read.
        let view = self.view.as_deref()?;
        let timetable = &self.source.timetable;
        let title = timetable.title.as_deref();
        Some(Effect::SaveLog {
            file_name: performance_log_file_name(&at, title),
            text: performance_log_text(PerformanceLogInput {
                lines,
                cut,
                timetable_title: title,
                start_time: timetable.start_time,
                view,
            }),
        })
    }

    /// why: settles every waiting request, as no answer can come now.
    fn fail(&mut self, message: String, effects: &mut Vec<Effect>) {
        self.status = SessionStatus::Error;
        self.error = Some(message.clone());
        self.failure = Some(message.clone());
        let result = CommandResult::refused(message);
        for (id, follow) in std::mem::take(&mut self.waiting) {
            self.settle(id, follow, &result, effects);
        }
    }

    /// Sends a request, or refuses it at once if the session has failed.
    fn request(
        &mut self,
        follow: Follow,
        message: impl FnOnce(RequestId) -> ToEngine,
    ) -> Option<RequestId> {
        let id = RequestId(self.next_id);
        self.next_id += 1;
        if let Some(failure) = &self.failure {
            let result = CommandResult::refused(failure.clone());
            // why: a refusal asks nothing of the window, so there are no effects to hand back.
            self.settle(id, follow, &result, &mut Vec::new());
            return None;
        }
        self.waiting.insert(id, follow);
        self.link.send(message(id));
        Some(id)
    }

    fn send_command(&mut self, command: SimCommand, follow: Follow) {
        self.request(follow, |id| ToEngine::Command { id, command });
    }

    fn settle(
        &mut self,
        id: RequestId,
        follow: Follow,
        result: &CommandResult,
        effects: &mut Vec<Effect>,
    ) {
        match follow {
            Follow::Quiet => {}
            Follow::Say(then) => {
                // why: a silent success clears the previous notice, as does a refusal that has its own message box.
                let already_said = !result.ok && result.announced;
                self.notice = result.message.clone().filter(|_| !already_said);
                match then {
                    Then::Nothing => {}
                    Then::ForgetRouteStart if result.ok => self.set_route_start(None),
                    Then::RememberRouteStart(at) if result.ok => self.set_route_start(Some(at)),
                    Then::OfferLock(at) if !result.ok && result.can_lock => self.offer_lock(at),
                    Then::ForgetRouteStart | Then::RememberRouteStart(_) | Then::OfferLock(_) => {}
                }
            }
            Follow::ResumeClock(seq) => {
                if seq == self.warning_resume_seq {
                    self.warning_resume = if result.ok {
                        WarningResume::Acked
                    } else {
                        WarningResume::None
                    };
                }
            }
            // why: a session that cannot answer is left to whoever reads `status`, which already says it failed.
            Follow::Snapshot => effects.push(Effect::SnapshotReady(id)),
            // why: a log request is only answered this way when it is refused.
            Follow::SaveLog(_) => self.notice = Some(NOT_RUNNING.to_owned()),
        }
    }

    /// why: RailOS stops the clock while it asks, so the train does not run on as the signaller reads.
    fn offer_lock(&mut self, at: Cell) {
        let clock_was_running = self.is_running();
        if clock_was_running {
            self.send_command(SimCommand::Pause, Follow::Quiet);
        }
        self.train_menu = None;
        self.lock_prompt = Some(LockPrompt {
            at,
            clock_was_running,
        });
    }

    fn is_running(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.run == RunState::Running)
    }
}

#[cfg(test)]
mod tests;
