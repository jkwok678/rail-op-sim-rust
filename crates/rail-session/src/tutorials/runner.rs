//! Stateful wrapper over the five tutorials for `rail-app` to hold.

use rail_sim::view_types::SimView;

use super::build::{BuildEditorSnapshot, BuildSession, build_card};
use super::control::{ControlProgress, control_card, note_control};
use super::operate::{OperateProgress, OperateSession, note_operate_progress, operate_card};
use super::pass::{PassProgress, note_pass, pass_card};
use super::practice_line::{PracticeLine, PracticeRailway};
use super::timetable::{
    TimetableRunProgress, TimetableSession, note_timetable_run, timetable_card,
};
use super::{LessonCard, LessonId};
use crate::saves::AppMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TutorialProgressState {
    Operate(OperateProgress),
    Build { intro_read: bool },
    Timetable(TimetableRunProgress),
    Pass(PassProgress),
    Control(ControlProgress),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TutorialRunner {
    lesson: LessonId,
    progress: TutorialProgressState,
}

impl TutorialRunner {
    pub fn new(lesson: LessonId) -> Self {
        let progress = match lesson {
            LessonId::Operate => TutorialProgressState::Operate(OperateProgress::default()),
            LessonId::Build => TutorialProgressState::Build { intro_read: false },
            LessonId::Timetable => {
                TutorialProgressState::Timetable(TimetableRunProgress::default())
            }
            LessonId::Pass => TutorialProgressState::Pass(PassProgress::default()),
            LessonId::Control => TutorialProgressState::Control(ControlProgress::default()),
        };
        Self { lesson, progress }
    }

    pub const fn lesson(&self) -> LessonId {
        self.lesson
    }

    pub const fn progress(&self) -> &TutorialProgressState {
        &self.progress
    }

    pub fn allows_mode(&self, mode: AppMode) -> bool {
        self.lesson.allows_mode(mode)
    }

    /// why: the first step of most lessons is only read, so no action of the user's ends it.
    pub fn advance_next(&mut self) {
        match &mut self.progress {
            TutorialProgressState::Operate(p) => p.intro_read = true,
            TutorialProgressState::Build { intro_read } => *intro_read = true,
            TutorialProgressState::Pass(p) => p.intro_read = true,
            TutorialProgressState::Control(p) => p.intro_read = true,
            TutorialProgressState::Timetable(_) => {}
        }
    }

    pub fn reset_progress(&mut self, keep_intro_read: bool) {
        match &mut self.progress {
            TutorialProgressState::Operate(p) => {
                *p = OperateProgress {
                    intro_read: keep_intro_read && p.intro_read,
                    ..OperateProgress::default()
                };
            }
            TutorialProgressState::Build { intro_read } => {
                *intro_read = keep_intro_read && *intro_read;
            }
            TutorialProgressState::Timetable(p) => {
                *p = TimetableRunProgress::default();
            }
            TutorialProgressState::Pass(p) => {
                *p = PassProgress {
                    intro_read: keep_intro_read && p.intro_read,
                    ..PassProgress::default()
                };
            }
            TutorialProgressState::Control(p) => {
                *p = ControlProgress {
                    intro_read: keep_intro_read && p.intro_read,
                    ..ControlProgress::default()
                };
            }
        }
    }

    pub fn on_mode_change(&mut self, new_mode: AppMode) {
        if let TutorialProgressState::Timetable(p) = &mut self.progress
            && new_mode != AppMode::Operate
        {
            *p = TimetableRunProgress::default();
        }
    }

    pub fn note_build_tracks(&mut self, total_tracks: usize) {
        if let TutorialProgressState::Build { intro_read } = &mut self.progress
            && total_tracks > 0
        {
            *intro_read = true;
        }
    }

    pub fn on_view_change(
        &mut self,
        before: Option<&SimView>,
        after: Option<&SimView>,
        railway: Option<&PracticeRailway>,
    ) {
        match &mut self.progress {
            TutorialProgressState::Operate(p) => {
                *p = note_operate_progress(*p, before, after);
            }
            TutorialProgressState::Pass(p) => {
                let prev = std::mem::take(p);
                *p = note_pass(prev, before, after);
            }
            TutorialProgressState::Control(p) => {
                *p = note_control(*p, before, after);
            }
            TutorialProgressState::Timetable(p) => {
                if let Some(railway) = railway {
                    *p = note_timetable_run(*p, railway, after);
                }
            }
            TutorialProgressState::Build { .. } => {}
        }
    }

    /// Card for `Operate`, `Pass`, or `Control`.
    pub fn operate_card(&self, session: &OperateSession<'_>, is_mac: bool) -> Option<LessonCard> {
        match &self.progress {
            TutorialProgressState::Operate(p) => Some(operate_card(p, session, is_mac)),
            TutorialProgressState::Pass(p) => Some(pass_card(p, session, is_mac)),
            TutorialProgressState::Control(p) => Some(control_card(p, session, is_mac)),
            TutorialProgressState::Build { .. } | TutorialProgressState::Timetable(_) => None,
        }
    }

    /// Card for `Build`.
    pub fn build_card(
        &self,
        line: &PracticeLine,
        editor: &BuildEditorSnapshot<'_>,
        is_mac: bool,
    ) -> Option<LessonCard> {
        let TutorialProgressState::Build { intro_read } = self.progress else {
            return None;
        };
        let session = BuildSession {
            intro_read: intro_read || editor.total_tracks > 0,
            line,
            editor,
        };
        Some(build_card(&session, is_mac))
    }

    /// Card for `Timetable`, using the runner's tracked run progress.
    pub fn timetable_card(
        &self,
        session: &TimetableSession<'_>,
        is_mac: bool,
    ) -> Option<LessonCard> {
        let TutorialProgressState::Timetable(progress) = self.progress else {
            return None;
        };
        let live = TimetableSession {
            progress,
            ..*session
        };
        Some(timetable_card(&live, is_mac))
    }
}
