//! Placing pieces and taking them away.

use rail_core::{
    map::area::{delete_cell, delete_top_element},
    timetable::Cell,
};

use crate::{
    Editor,
    marks::GestureMarks,
    pieces::{Piece, fill_area, place},
    pointer::Pointer,
    tools::Tool,
};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Add {
    /// The cell under the pointer, where the piece is shown before it is placed.
    pub hovered: Option<Cell>,
}

impl Editor {
    pub(crate) fn add_preview(&mut self, p: Pointer) {
        self.add.hovered = Some(p.cell);
    }

    pub(crate) fn add_click(&mut self, p: Pointer) {
        let Some(piece) = self.piece else {
            return;
        };
        let Cell { gx, gy } = p.cell;
        self.commit(piece.undo_label(), |map| place(map, piece, gx, gy));
    }

    /// Takes off a level crossing, then a platform, then what is left.
    pub(crate) fn add_right_click(&mut self, p: Pointer) {
        let Cell { gx, gy } = p.cell;
        // why: a crossing or a platform sits on the track, so each peels off before the cell itself is deleted.
        if self.commit("Remove level crossing", |map| {
            map.remove_level_crossing(gx, gy)
        }) || self.commit("Remove platform", |map| map.remove_platform(gx, gy))
        {
            return;
        }
        self.commit("Delete element", |map| delete_top_element(map, gx, gy));
    }

    pub(crate) fn add_marks(&self, marks: &mut GestureMarks) {
        if self.tool() == Tool::Add {
            marks.ghost = self.piece.zip(self.add.hovered);
        }
    }

    /// Empties a cell in one step.
    ///
    /// why: Delete names the whole cell, so it does at once what right-clicking does in several steps.
    pub fn delete_cell(&mut self, cell: Cell) {
        if self.editable() {
            self.commit("Delete element", |map| delete_cell(map, cell.gx, cell.gy));
        }
    }

    /// Fills the free cells of the selected area, and says whether anything was placed.
    pub fn fill_selection(&mut self, piece: Piece) -> bool {
        let Some(area) = self.selected_area else {
            return false;
        };
        self.commit("Fill area", |map| fill_area(map, area, piece)) > 0
    }
}

#[cfg(test)]
mod tests;
