//! Placing, editing and moving labels and pictures.

use std::sync::Arc;

use rail_core::{
    elements::Font,
    map::{TextId, pictures::PictureImage},
    timetable::Cell,
};

use crate::{
    Editor,
    marks::{GestureMarks, LabelRef},
    naming::NameableKind,
    pointer::{GridPoint, Pointer, Release},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LabelKind {
    #[default]
    Text,
    Picture,
}

/// What the text dialog is open for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PendingText {
    Place(GridPoint),
    Edit(TextId),
}

#[derive(Debug, Clone, Default)]
pub struct Label {
    /// What a click adds. Both kinds can be moved and removed whichever is chosen.
    pub kind: LabelKind,
    pub picture: Option<Arc<PictureImage>>,
    /// In RailOS pixels; `None` leaves labels exactly where the pointer puts them.
    pub step: Option<u8>,
    pub pending: Option<PendingText>,
    /// The element whose name the dialog is asking for.
    pub pending_name: Option<(Cell, NameableKind)>,
    /// What is dragged, how far from its position it was grabbed, and where it is shown.
    pub(crate) drag: Option<(LabelRef, GridPoint, Option<GridPoint>)>,
    /// Where a chosen picture is shown before it is placed.
    pub(crate) ghost_at: Option<GridPoint>,
    /// Whether there is something to drag under the pointer.
    pub(crate) over_item: bool,
}

impl Editor {
    pub(crate) fn text_down(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn text_move(&mut self, _p: Pointer) -> bool {
        unreachable!("not written yet")
    }

    pub(crate) fn text_release(&mut self, _p: Pointer, _how: Release) -> bool {
        unreachable!("not written yet")
    }

    pub(crate) fn text_preview(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn text_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn text_right_click(&mut self, _p: Pointer) {
        unreachable!("not written yet")
    }

    pub(crate) fn text_marks(&self, _marks: &mut GestureMarks) {
        unreachable!("not written yet")
    }

    pub fn set_label_kind(&mut self, _kind: LabelKind) {
        unreachable!("not written yet")
    }

    /// The picture that clicks place, or `None` to stop placing.
    pub fn set_picture(&mut self, _picture: Option<Arc<PictureImage>>) {
        unreachable!("not written yet")
    }

    pub fn place_text(&mut self, _at: GridPoint, _content: &str, _font: Font) {
        unreachable!("not written yet")
    }

    /// An empty text removes the label. `font` of `None` leaves the look as it is.
    pub fn update_text(&mut self, _id: TextId, _content: &str, _font: Option<Font>) {
        unreachable!("not written yet")
    }

    pub fn name_element(&mut self, _cell: Cell, _content: &str, _kind: NameableKind) {
        unreachable!("not written yet")
    }
}
