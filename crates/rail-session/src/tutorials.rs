//! The five interactive tutorials: lesson metadata, practice-line inspection,
//! pure step-derivation state machines, and a small runner wrapper.

pub mod build;
pub mod control;
pub mod operate;
pub mod pass;
pub mod practice_line;
pub mod runner;
pub mod timetable;

use crate::saves::AppMode;

pub use build::{BUILD_STEPS, BuildEditorSnapshot, BuildSession, BuildTool, build_card};
pub use control::{CONTROL_STEPS, ControlProgress, PassedState, control_card, note_control};
pub use operate::{
    OperateProgress, OperateSession, TUTORIAL_STEPS, cancel_off_first, has_arrived,
    note_operate_progress, operate_card, operate_hints, operate_problem, route_set_east,
    route_set_through, session_problem,
};
pub use pass::{PASS_STEPS, PassProgress, note_pass, pass_card};
pub use practice_line::{
    FaultKind, PracticeLine, PracticePiece, PracticeRailway, STATION_SQUARES, platforms_of,
    practice_railway, read_practice_line, runs_east, station_name,
};
pub use runner::{TutorialProgressState, TutorialRunner};
pub use timetable::{
    PickField, TIMETABLE_STEPS, TimetableRunProgress, TimetableSession, note_timetable_run,
    timetable_card,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LessonId {
    Operate,
    Build,
    Timetable,
    Pass,
    Control,
}

impl LessonId {
    pub const ALL: [Self; 5] = [
        Self::Operate,
        Self::Build,
        Self::Timetable,
        Self::Pass,
        Self::Control,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Operate => "Run a railway",
            Self::Build => "Build a railway",
            Self::Timetable => "Write a timetable",
            Self::Pass => "Pass two trains",
            Self::Control => "Take control of a train",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Operate => "Set routes for one train on a small ready-made railway. Start here.",
            Self::Build => "Lay a line with one station and two signals, from an empty map.",
            Self::Timetable => "Add one train to a railway, then open Operate and run it.",
            Self::Pass => {
                "Bring trains from both ends of a single line past each other at a station."
            }
            Self::Control => {
                "Drive a train past a red signal by hand, then give it back to its timetable."
            }
        }
    }

    pub const fn steps(self) -> usize {
        match self {
            Self::Operate => TUTORIAL_STEPS,
            Self::Build => BUILD_STEPS,
            Self::Timetable => TIMETABLE_STEPS,
            Self::Pass => PASS_STEPS,
            Self::Control => CONTROL_STEPS,
        }
    }

    pub const fn finish_label(self) -> &'static str {
        match self {
            Self::Operate => "Build a railway",
            Self::Build => "Write a timetable",
            Self::Timetable => "Pass two trains",
            Self::Pass => "Take control of a train",
            Self::Control => "Choose a railway",
        }
    }

    /// why: entering any mode outside this slice ends the lesson.
    pub const fn modes(self) -> &'static [AppMode] {
        match self {
            Self::Operate | Self::Pass | Self::Control => &[AppMode::Operate],
            Self::Build => &[AppMode::Railway],
            Self::Timetable => &[AppMode::Timetable, AppMode::Operate],
        }
    }

    pub fn allows_mode(self, mode: AppMode) -> bool {
        self.modes().contains(&mode)
    }

    /// The lesson offered by the finish button, or `None` after the final lesson.
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Operate => Some(Self::Build),
            Self::Build => Some(Self::Timetable),
            Self::Timetable => Some(Self::Pass),
            Self::Pass => Some(Self::Control),
            Self::Control => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LessonCard {
    /// why: from 1, and out of the lesson's `steps`.
    pub step: usize,
    pub title: &'static str,
    pub text: String,
    /// why: the lesson can only go on after Start again.
    pub stuck: bool,
    pub can_next: bool,
    pub can_restart: bool,
}

#[cfg(test)]
mod tests;
