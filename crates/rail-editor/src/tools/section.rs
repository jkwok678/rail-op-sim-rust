//! The stretch of track between two clicks, and its speed and length.

use rail_core::timetable::Cell;

use crate::{Editor, marks::GestureMarks, pointer::Pointer};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionEdit {
    pub main_speed: f64,
    pub main_length: f64,
    pub secondary_speed: Option<f64>,
    pub secondary_length: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    pub start: Option<Cell>,
    pub end: Option<Cell>,
    /// The track of the section, from start to end.
    pub cells: Vec<Cell>,
    /// Whether track with its own speed or length is coloured.
    pub(crate) tinted: bool,
    /// why: the purple would cover the speed and length colours just applied.
    pub(crate) route_hidden: bool,
    /// The cell under the pointer, and the way there from the start.
    pub(crate) preview: Option<(Cell, Option<Vec<Cell>>)>,
}

impl Editor {
    pub(crate) fn section_preview(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn section_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn section_marks(&self, _marks: &mut GestureMarks) {
        unreachable!("not written yet")
    }

    pub fn apply_section_edit(&mut self, _edit: SectionEdit) {
        unreachable!("not written yet")
    }

    pub fn restore_section(&mut self) {
        unreachable!("not written yet")
    }

    /// Every piece of the railway, not only the section.
    pub fn restore_all_defaults(&mut self) {
        unreachable!("not written yet")
    }

    pub fn clear_section(&mut self) {
        unreachable!("not written yet")
    }
}
