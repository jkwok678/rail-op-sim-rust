//! Placing, editing and moving labels and pictures.

use std::sync::Arc;

use rail_core::{
    elements::Font,
    js,
    map::{PictureId, TextId, picture_size::picture_size, pictures::PictureImage},
    timetable::Cell,
};

use crate::{
    Editor,
    marks::{GestureMarks, LabelRef},
    naming::{self, NameableKind},
    pixel_step::snap_to_step,
    pointer::{Button, GridPoint, Pointer, Release},
};

/// why: a label lies on the middle line of its row, and a picture has its corner where cells meet.
const TEXT_ORIGIN: f64 = 0.0;
const PICTURE_ORIGIN: f64 = -0.5;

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
    pub(crate) fn text_down(&mut self, p: Pointer) {
        self.label.drag = None;
        if p.button != Button::Primary {
            return;
        }
        self.label.drag = self.item_at(p).and_then(|item| {
            let from = self.item_position(item)?;
            let offset = GridPoint {
                x: p.at.x - from.x,
                y: p.at.y - from.y,
            };
            Some((item, offset, None))
        });
    }

    /// why: text is drawn over pictures, so it is found first.
    fn item_at(&self, p: Pointer) -> Option<LabelRef> {
        self.text_under(p)
            .map(LabelRef::Text)
            .or_else(|| self.picture_under(p.at).map(LabelRef::Picture))
    }

    fn text_under(&self, p: Pointer) -> Option<TextId> {
        p.text.filter(|&id| self.map().text(id).is_some())
    }

    /// why: a later picture is drawn over an earlier one, so the last that covers the point is the one on top.
    fn picture_under(&self, at: GridPoint) -> Option<PictureId> {
        self.map()
            .pictures()
            .filter(|(_, picture)| {
                let size = picture_size(picture.image());
                let (left, top) = (picture.location_x(), picture.location_y());
                at.x >= left && at.x < left + size.width && at.y <= top && at.y > top - size.height
            })
            .last()
            .map(|(id, _)| id)
    }

    fn item_position(&self, item: LabelRef) -> Option<GridPoint> {
        let (x, y) = match item {
            LabelRef::Text(id) => {
                let text = self.map().text(id)?;
                (text.location_x(), text.location_y())
            }
            LabelRef::Picture(id) => {
                let picture = self.map().picture(id)?;
                (picture.location_x(), picture.location_y())
            }
        };
        Some(GridPoint { x, y })
    }

    /// `origin` is one place on the grid of steps, measured rightwards and downwards.
    fn snap(&self, at: GridPoint, origin: f64) -> GridPoint {
        GridPoint {
            x: snap_to_step(at.x, self.label.step, origin),
            // why: halves must round down the screen, as they round rightwards across it.
            y: -snap_to_step(-at.y, self.label.step, origin),
        }
    }

    fn drop_point(&self, item: LabelRef, offset: GridPoint, at: GridPoint) -> GridPoint {
        let origin = match item {
            LabelRef::Text(_) => TEXT_ORIGIN,
            LabelRef::Picture(_) => PICTURE_ORIGIN,
        };
        let free = GridPoint {
            x: at.x - offset.x,
            y: at.y - offset.y,
        };
        self.snap(free, origin)
    }

    pub(crate) fn text_move(&mut self, p: Pointer) -> bool {
        let Some((item, offset, _)) = self.label.drag else {
            return false;
        };
        let shown = self.drop_point(item, offset, p.at);
        self.label.drag = Some((item, offset, Some(shown)));
        self.label.ghost_at = None;
        true
    }

    pub(crate) fn text_release(&mut self, p: Pointer, how: Release) -> bool {
        let Some((item, offset, _)) = self.label.drag.take() else {
            return false;
        };
        if how != Release::Drag {
            return how == Release::Cancelled;
        }
        let GridPoint { x, y } = self.drop_point(item, offset, p.at);
        match item {
            LabelRef::Text(id) => {
                self.commit("Move text", |map| map.move_text(id, x, y));
            }
            LabelRef::Picture(id) => {
                self.commit("Move picture", |map| map.move_picture(id, x, y));
            }
        }
        true
    }

    pub(crate) fn text_preview(&mut self, p: Pointer) {
        self.label.over_item = self.item_at(p).is_some();
        self.label.ghost_at = Some(self.snap(p.at, PICTURE_ORIGIN));
    }

    pub(crate) fn text_click(&mut self, p: Pointer) {
        if self.label.kind == LabelKind::Picture {
            if let Some(image) = self.label.picture.clone() {
                let GridPoint { x, y } = self.snap(p.at, PICTURE_ORIGIN);
                let placed = self.commit("Add picture", |map| map.add_picture(image, x, y));
                if let Err(error) = placed {
                    self.problem = Some(error.0);
                }
            }
            return;
        }
        if let Some(id) = self.text_under(p) {
            self.label.pending = Some(PendingText::Edit(id));
        } else if let Some(kind) = naming::nameable_kind_at(self.map(), p.cell.gx, p.cell.gy) {
            self.label.pending_name = Some((p.cell, kind));
        } else {
            self.label.pending = Some(PendingText::Place(self.snap(p.at, TEXT_ORIGIN)));
        }
    }

    pub(crate) fn text_right_click(&mut self, p: Pointer) {
        match self.item_at(p) {
            Some(LabelRef::Text(id)) => {
                self.commit("Delete text", |map| map.delete_text(id));
            }
            Some(LabelRef::Picture(id)) => {
                self.commit("Delete picture", |map| map.delete_picture(id));
            }
            None => {}
        }
    }

    pub(crate) fn text_marks(&self, marks: &mut GestureMarks) {
        marks.moved = self
            .label
            .drag
            .and_then(|(item, _, shown)| Some((item, shown?)));
        marks.picture_ghost = self.label.picture.clone().zip(self.label.ghost_at);
    }

    pub fn set_label_kind(&mut self, kind: LabelKind) {
        self.label.kind = kind;
        self.label.picture = None;
    }

    /// The picture that clicks place, or `None` to stop placing.
    pub fn set_picture(&mut self, picture: Option<Arc<PictureImage>>) {
        self.label.picture = picture;
    }

    pub fn place_text(&mut self, at: GridPoint, content: &str, font: Font) {
        self.label.pending = None;
        let content = js::trim(content);
        if self.editable() && !content.is_empty() {
            self.commit("Add text", |map| {
                map.create_add_text(at.x, at.y, content, font)
            });
        }
    }

    /// An empty text removes the label. `font` of `None` leaves the look as it is.
    pub fn update_text(&mut self, id: TextId, content: &str, font: Option<Font>) {
        self.label.pending = None;
        if !self.editable() || self.map().text(id).is_none() {
            return;
        }
        let content = js::trim(content);
        let keeps = !content.is_empty();
        let label = if keeps { "Edit text" } else { "Delete text" };
        self.commit(label, |map| {
            map.change_delete_text(id, content, keeps);
            if let Some(font) = font {
                map.edit_text(id, |text| text.set_font(font));
            }
        });
    }

    pub fn name_element(&mut self, cell: Cell, content: &str, kind: NameableKind) {
        self.label.pending_name = None;
        let Cell { gx, gy } = cell;
        if !self.editable() || naming::name_at(self.map(), gx, gy, kind).is_none() {
            return;
        }
        let name = js::trim(content);
        let label = if name.is_empty() {
            "Remove name"
        } else {
            "Name element"
        };
        self.commit(label, |map| {
            naming::set_element_name(map, gx, gy, kind, name);
        });
    }
}

#[cfg(test)]
mod tests;
