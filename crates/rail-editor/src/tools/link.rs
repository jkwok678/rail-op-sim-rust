//! Pairing the two ends of a link.

use rail_core::{map::TrackId, timetable::Cell, track::TrackKind};

use crate::{
    Editor,
    marks::{END_COLOUR, GestureMarks, INVALID_COLOUR, START_COLOUR, cell_of},
    pointer::Pointer,
};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Link {
    /// The end that was clicked first.
    pub first: Option<TrackId>,
    pub hovered: Option<Cell>,
}

impl Editor {
    pub(crate) fn link_preview(&mut self, p: Pointer) {
        self.link.hovered = self.link.first.map(|_| p.cell);
    }

    pub(crate) fn link_click(&mut self, p: Pointer) {
        // why: the click takes the first pick or finishes the pairing, so the preview no longer describes the next one.
        self.link.hovered = None;
        let Some(clicked) = self.linked_track_at(p.cell) else {
            return;
        };
        match self.link.first {
            Some(first) if first == clicked => {}
            Some(first) if self.map().track(first).is_some() => {
                self.link.first = None;
                self.commit("Link portals", |map| {
                    map.connect_linked_tracks(first, clicked)
                });
            }
            Some(_) | None => self.link.first = Some(clicked),
        }
    }

    fn linked_track_at(&self, cell: Cell) -> Option<TrackId> {
        let id = self.map().track_id_at(cell.gx, cell.gy)?;
        (self.map().track(id)?.kind() == TrackKind::Linked).then_some(id)
    }

    pub(crate) fn link_tool_marks(&self, marks: &mut GestureMarks) {
        let Some(first) = self.link.first else { return };
        let Some(start) = self.map().track(first).map(cell_of) else {
            return;
        };
        marks.outlines.push((start, START_COLOUR));
        let Some(hovered) = self.link.hovered else {
            return;
        };
        // why: pairing needs a second, different portal; anything else cannot complete the gesture.
        let pairable = self.linked_track_at(hovered).is_some_and(|id| id != first);
        let colour = if pairable { END_COLOUR } else { INVALID_COLOUR };
        marks.outlines.push((hovered, colour));
        if pairable {
            marks.link_line = Some((start, hovered));
        }
    }
}

#[cfg(test)]
mod tests;
