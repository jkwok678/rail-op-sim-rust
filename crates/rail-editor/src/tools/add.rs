//! Placing pieces and taking them away.

use rail_core::timetable::Cell;

use crate::{Editor, marks::GestureMarks, pieces::Piece, pointer::Pointer};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Add {
    /// The cell under the pointer, where the piece is shown before it is placed.
    pub hovered: Option<Cell>,
}

impl Editor {
    pub(crate) fn add_preview(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn add_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    /// Takes off a level crossing, then a platform, then what is left.
    pub(crate) fn add_right_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn add_marks(&self, _marks: &mut GestureMarks) {
        unreachable!("not written yet")
    }

    /// Empties a cell in one step.
    pub fn delete_cell(&mut self, _cell: Cell) {
        unreachable!("not written yet")
    }

    /// Fills the free cells of the selected area, and says whether anything was placed.
    pub fn fill_selection(&mut self, _piece: Piece) -> bool {
        unreachable!("not written yet")
    }
}
