//! The stretch of track between two clicks, and its speed and length.

use rail_core::{
    map::{
        RailMap, TrackId,
        connectivity::{PathOptions, find_path_between},
    },
    timetable::Cell,
};

use crate::{
    Editor,
    marks::{END_COLOUR, GestureMarks, INVALID_COLOUR, START_COLOUR, cell_of},
    pointer::Pointer,
};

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
    /// why: a hover takes over the outline of the end, so none is left when the hover goes.
    end_outlined: bool,
}

impl Editor {
    pub(crate) fn section_preview(&mut self, p: Pointer) {
        let cell = p.cell;
        let end = self.map().track_id_at(cell.gx, cell.gy);
        // why: a click on the start picks the same cell again, so that hover shows no route.
        let (Some(start), Some(end)) = (self.section.start.filter(|&s| s != cell), end) else {
            if self.section.preview.take().is_some() {
                self.section.end_outlined = false;
            }
            return;
        };
        if matches!(self.section.preview, Some((at, _)) if at == cell) {
            return;
        }
        let route = self.section_route(start, end);
        self.section.preview = Some((cell, route));
        self.section.end_outlined = false;
    }

    fn section_route(&self, start: Cell, end: TrackId) -> Option<Vec<Cell>> {
        let map = self.map();
        let start = map.track_id_at(start.gx, start.gy)?;
        let path = find_path_between(map, start, end, PathOptions::default())?;
        Some(
            path.iter()
                .filter_map(|&id| map.track(id).map(cell_of))
                .collect(),
        )
    }

    pub(crate) fn section_click(&mut self, p: Pointer) {
        let cell = p.cell;
        let Some(end) = self.map().track_id_at(cell.gx, cell.gy) else {
            self.cancel_section();
            return;
        };
        let Some(start) = self.section.start else {
            self.clear_section();
            self.section.start = Some(cell);
            return;
        };
        let Some(route) = self.section_route(start, end) else {
            self.cancel_section();
            return;
        };
        self.section = Section {
            start: Some(start),
            end: Some(cell),
            cells: route,
            tinted: true,
            route_hidden: false,
            preview: None,
            end_outlined: true,
        };
    }

    fn cancel_section(&mut self) {
        self.clear_section();
        self.section.tinted = false;
    }

    pub(crate) fn section_marks(&self, marks: &mut GestureMarks) {
        let section = &self.section;
        let Some(start) = section.start else { return };
        if !section.route_hidden {
            marks.section.clone_from(&section.cells);
        }
        marks.outlines.push((start, START_COLOUR));
        match &section.preview {
            Some((end, Some(route))) => {
                if route.len() > 1 {
                    marks.route_line.clone_from(route);
                }
                marks.outlines.push((*end, END_COLOUR));
            }
            Some((end, None)) => marks.outlines.push((*end, INVALID_COLOUR)),
            None => {
                if let Some(end) = section.end.filter(|_| section.end_outlined) {
                    marks.outlines.push((end, END_COLOUR));
                }
            }
        }
    }

    pub fn apply_section_edit(&mut self, edit: SectionEdit) {
        self.change_section("Change speed & length", |map, id| {
            map.set_main_speed(id, edit.main_speed);
            map.set_main_length(id, edit.main_length);
            if let Some(speed) = edit.secondary_speed {
                map.set_secondary_speed(id, speed);
            }
            if let Some(length) = edit.secondary_length {
                map.set_secondary_length(id, length);
            }
        });
    }

    pub fn restore_section(&mut self) {
        self.change_section("Restore section defaults", RailMap::restore_track_defaults);
    }

    fn change_section(&mut self, label: &str, mut change: impl FnMut(&mut RailMap, TrackId)) {
        if !self.editable() {
            return;
        }
        let ids: Vec<TrackId> = self
            .section
            .cells
            .iter()
            .filter_map(|cell| self.map().track_id_at(cell.gx, cell.gy))
            .collect();
        self.commit(label, |map| {
            for id in ids {
                change(map, id);
            }
        });
        self.section.tinted = true;
        self.section.route_hidden = true;
    }

    /// Every piece of the railway, not only the section.
    pub fn restore_all_defaults(&mut self) {
        if !self.editable() {
            return;
        }
        let ids: Vec<TrackId> = self.map().tracks().map(|(id, _)| id).collect();
        self.commit("Restore all defaults", |map| {
            for id in ids {
                map.restore_track_defaults(id);
            }
        });
        self.section.tinted = true;
        // why: the open form still holds the old values, and applying it would bring them back.
        self.clear_section();
    }

    pub fn clear_section(&mut self) {
        self.section = Section {
            tinted: self.section.tinted,
            ..Section::default()
        };
    }
}

#[cfg(test)]
mod tests;
