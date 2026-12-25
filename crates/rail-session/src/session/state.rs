//! How what the session holds changes as views, log lines and gestures arrive.

use std::sync::Arc;

use rail_core::timetable::Cell;
use rail_sim::types::{LogLine, RouteKind, RunState, TrainId};
use rail_sim::view_types::SimView;

use super::{
    LOG_LIMIT, NumberedLogLine, ScreenWarning, Session, TrainDialogKind, TrainDialogState,
    TrainMenuState, WARNING_LIMIT, WarningResume,
};

impl Session {
    /// why: a menu, dialog or timetable of a train that has left goes with it.
    pub(super) fn set_view(&mut self, view: Arc<SimView>) {
        let live = |id: TrainId| view.trains.iter().any(|train| train.id == id);
        self.call_on_armed =
            self.call_on_armed && view.trains.iter().any(|train| train.calling_on_allowed);
        if self.warning_resume == WarningResume::Acked && view.run == RunState::Running {
            self.warning_resume = WarningResume::None;
        }
        // why: a message takes the menu away, as the engine refuses every order until it is closed.
        self.train_menu = self
            .train_menu
            .filter(|menu| view.message.is_none() && live(menu.train_id));
        self.train_dialog = self.train_dialog.filter(|dialog| live(dialog.train_id));
        // why: rows of trains that have left would otherwise stay in the tooltip forever.
        self.timetables.retain(|&id, _| live(id));
        self.view = Some(view);
    }

    /// why: lines `replayed` from a saved session are logged but not shown as warnings, so a resume is quiet.
    pub(super) fn append_log(&mut self, lines: Vec<LogLine>, replayed: bool) {
        for line in lines {
            let seq = self.log.last().map_or(0, |last| last.seq) + 1;
            if let Some(text) = line.screen.as_ref().filter(|_| !replayed) {
                self.warnings.push(ScreenWarning {
                    seq,
                    text: text.clone(),
                });
            }
            self.log.push(NumberedLogLine { seq, line });
        }
        let old = self.log.len().saturating_sub(LOG_LIMIT);
        self.log.drain(..old);
        let old = self.warnings.len().saturating_sub(WARNING_LIMIT);
        self.warnings.drain(..old);
    }

    pub fn remove_warning(&mut self, seq: u64) {
        self.warnings.retain(|warning| warning.seq != seq);
    }

    fn drop_gestures(&mut self) {
        self.route_start = None;
        self.route_via.clear();
        self.train_menu = None;
    }

    pub(super) fn set_route_kind(&mut self, kind: RouteKind) {
        self.drop_gestures();
        self.route_kind = kind;
        self.cancel_armed = false;
        self.call_on_armed = false;
    }

    pub(super) fn set_cancel_armed(&mut self, armed: bool) {
        self.drop_gestures();
        self.cancel_armed = armed;
        self.call_on_armed = false;
    }

    pub(super) fn set_call_on_armed(&mut self, armed: bool) {
        self.drop_gestures();
        self.call_on_armed = armed;
        self.cancel_armed = false;
    }

    pub(super) fn set_route_start(&mut self, cell: Option<Cell>) {
        self.drop_gestures();
        self.route_start = cell;
        self.call_on_armed = false;
    }

    pub fn open_train_menu(&mut self, train_id: TrainId, screen_x: f32, screen_y: f32) {
        self.train_menu = Some(TrainMenuState {
            train_id,
            screen_x,
            screen_y,
        });
    }

    pub fn close_train_menu(&mut self) {
        self.train_menu = None;
    }

    pub fn open_train_dialog(&mut self, kind: TrainDialogKind, train_id: TrainId) {
        self.train_menu = None;
        self.train_dialog = Some(TrainDialogState { kind, train_id });
    }

    pub fn close_train_dialog(&mut self) {
        self.train_dialog = None;
    }

    pub fn set_notice(&mut self, notice: Option<String>) {
        self.notice = notice;
    }

    /// why: one answer for the keys and for Escape, so neither can act behind a dialog the other yields to.
    pub fn operate_dialog_open(&self) -> bool {
        self.train_dialog.is_some()
            || self.lock_prompt.is_some()
            || self
                .view
                .as_ref()
                .is_some_and(|view| view.message.is_some())
    }
}
