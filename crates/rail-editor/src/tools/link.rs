//! Pairing the two ends of a link.

use rail_core::{map::TrackId, timetable::Cell};

use crate::{Editor, marks::GestureMarks, pointer::Pointer};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Link {
    /// The end that was clicked first.
    pub first: Option<TrackId>,
    pub hovered: Option<Cell>,
}

impl Editor {
    pub(crate) fn link_preview(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn link_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn link_tool_marks(&self, _marks: &mut GestureMarks) {
        unreachable!("not written yet")
    }
}
