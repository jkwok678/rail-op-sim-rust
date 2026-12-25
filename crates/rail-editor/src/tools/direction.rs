//! The preferred directions along a route between two clicks.

use rail_core::timetable::Cell;

use crate::{
    Editor,
    marks::{GestureMarks, Leg},
    pointer::Pointer,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DirectionMode {
    #[default]
    Set,
    /// why: the way back from a route drawn by mistake.
    Erase,
}

#[derive(Debug, Clone, Default)]
pub struct Direction {
    pub start: Option<Cell>,
    pub mode: DirectionMode,
    pub hint: Option<&'static str>,
    /// The cell under the pointer, and the legs the next click would change.
    pub(crate) preview: Option<(Cell, Option<Vec<Leg>>)>,
}

impl Editor {
    pub(crate) fn direction_preview(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn direction_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn direction_right_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn direction_tool_marks(&self, _marks: &mut GestureMarks) {
        unreachable!("not written yet")
    }

    /// Changes what the next route does, which gives up one half made.
    pub fn set_direction_mode(&mut self, _mode: DirectionMode) {
        unreachable!("not written yet")
    }
}
