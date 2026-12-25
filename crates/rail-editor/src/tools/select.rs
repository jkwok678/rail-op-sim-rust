//! Selecting, and the piece picked up by cut, copy and paste.

use std::sync::Arc;

use rail_core::{
    map::{AreaValues, MapArea, MapPiece, RailMap},
    timetable::Cell,
    track::{SignalAspect, Turn},
};

use crate::{
    Editor,
    marks::GestureMarks,
    pointer::{Pointer, Release},
    tools::section::SectionEdit,
};

/// A piece that follows the pointer until it is placed.
#[derive(Debug, Clone)]
pub struct Held {
    pub piece: MapPiece,
    /// The piece as a map of its own, for drawing.
    pub map: Arc<RailMap>,
    /// Where its bottom left cell is.
    pub at: Cell,
    /// The area it was cut from, or `None` for a copy.
    pub original: Option<MapArea>,
    /// How many pieces placing it here would replace.
    pub replaced: usize,
    /// The cell of the piece that is under the pointer.
    pub(crate) grabbed: (i32, i32),
    /// why: a turned cut put down where it came from still changes the map.
    pub(crate) turned: bool,
}

/// The state behind selecting that no panel needs.
#[derive(Debug, Clone, Default)]
pub(crate) struct Select {
    /// The press, and the corner dragged to once it is a drag.
    pub drag: Option<(Cell, Option<Cell>)>,
    /// why: without names, because two places cannot share one.
    pub copied: Option<(MapPiece, Cell)>,
}

/// What the panel of one element applies.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementEdit {
    pub speed_and_length: Option<SectionEdit>,
    /// `None` for a piece that cannot have a name. An empty name removes it.
    pub name: Option<String>,
    pub aspect: Option<SignalAspect>,
}

impl Editor {
    pub(crate) fn select_down(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    /// Whether the tool holds the pointer.
    pub(crate) fn select_move(&mut self, _p: Pointer) -> bool {
        unreachable!("not written yet")
    }

    /// Whether that was all there is to do about this release.
    pub(crate) fn select_release(&mut self, _p: Pointer, _how: Release) -> bool {
        unreachable!("not written yet")
    }

    pub(crate) fn select_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn select_right_click(&mut self) {
        unreachable!("not written yet")
    }

    /// Drops a gesture whose elements may be about to go, for an undo or a load.
    pub(crate) fn reset_select(&mut self) {
        unreachable!("not written yet")
    }

    /// Clears a selected element that an undo took away.
    pub(crate) fn recheck_selection(&mut self) {
        unreachable!("not written yet")
    }

    pub(crate) fn select_marks(&self, _marks: &mut GestureMarks) {
        unreachable!("not written yet")
    }

    /// Picks up the selected area, leaving the original dimmed until it is placed. Returns the piece for the clipboard.
    pub fn cut_selection(&mut self) -> Option<MapPiece> {
        unreachable!("not written yet")
    }

    pub fn copy_selection(&mut self) -> Option<MapPiece> {
        unreachable!("not written yet")
    }

    /// Picks up `from_clipboard` if another window put it there, and otherwise what was copied last here.
    pub fn paste(&mut self, _from_clipboard: Option<MapPiece>) {
        unreachable!("not written yet")
    }

    /// Mirrors or rotates the held piece, or else the selected area.
    pub fn turn_selection(&mut self, _turn: Turn) {
        unreachable!("not written yet")
    }

    /// Lets go of the held piece without placing it.
    pub fn drop_piece(&mut self) {
        unreachable!("not written yet")
    }

    /// Removes the selected area or the selected element.
    pub fn delete_selection(&mut self) {
        unreachable!("not written yet")
    }

    pub fn apply_area_values(&mut self, _values: AreaValues) {
        unreachable!("not written yet")
    }

    pub fn allow_both_directions(&mut self) {
        unreachable!("not written yet")
    }

    pub fn apply_element_edit(&mut self, _edit: ElementEdit) {
        unreachable!("not written yet")
    }
}
