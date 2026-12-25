//! The preferred directions along a route between two clicks.

use rail_core::{
    map::{
        TrackId,
        connectivity::{
            PathOptions, clear_preferred_directions_along_path, find_path_between,
            resolve_path_directions, set_preferred_directions_along_path,
        },
    },
    timetable::Cell,
};

use crate::{
    Editor,
    marks::{
        END_COLOUR, GestureMarks, INVALID_COLOUR, Leg, PREVIEW_ERASE_COLOUR, START_COLOUR,
        START_ERASE_COLOUR, cell_of,
    },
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
    pub(crate) fn direction_preview(&mut self, p: Pointer) {
        let cell = p.cell;
        let end = self.map().track_id_at(cell.gx, cell.gy);
        // why: a click on the start cancels the gesture, so that hover shows no route.
        let (Some(start), Some(end)) = (self.direction.start.filter(|&s| s != cell), end) else {
            self.direction.preview = None;
            return;
        };
        if matches!(self.direction.preview, Some((at, _)) if at == cell) {
            return;
        }
        self.direction.preview = Some((cell, self.direction_legs(start, end)));
    }

    /// Only the legs a click would change, so a switch's untouched spur is not implied.
    fn direction_legs(&self, start: Cell, end: TrackId) -> Option<Vec<Leg>> {
        let map = self.map();
        let start = map.track_id_at(start.gx, start.gy)?;
        let one_way = PathOptions {
            respect_one_way: true,
        };
        let path = find_path_between(map, start, end, one_way)?;
        let legs = path.iter().zip(resolve_path_directions(map, &path));
        Some(
            legs.filter_map(|(&id, leg)| {
                let (track, leg) = (map.track(id)?, leg?);
                Some(Leg {
                    cell: cell_of(track),
                    entry: leg.entry,
                    exit: leg.exit,
                })
            })
            .collect(),
        )
    }

    pub(crate) fn direction_click(&mut self, p: Pointer) {
        // why: the toolbar disables the tool on a disconnected map, but the map can change mid-gesture.
        if !self.report().connected {
            return;
        }
        let cell = p.cell;
        let Some(end) = self.map().track_id_at(cell.gx, cell.gy) else {
            self.end_direction();
            return;
        };
        let Some(start) = self.direction.start else {
            self.direction.start = Some(cell);
            self.direction.preview = None;
            return;
        };
        let start = self
            .map()
            .track_id_at(start.gx, start.gy)
            .filter(|_| start != cell);
        let Some(start) = start else {
            self.end_direction();
            return;
        };
        match self.direction.mode {
            DirectionMode::Erase => {
                self.commit("Erase directions", |map| {
                    clear_preferred_directions_along_path(map, start, end)
                });
            }
            DirectionMode::Set => {
                let result = self.commit("Set directions", |map| {
                    set_preferred_directions_along_path(map, start, end)
                });
                // why: the route ends facing a switch, and the next click past it chooses the branch.
                if result.is_some_and(|result| result.facing_switch_endpoint) {
                    self.direction.hint = Some("Click past the switch to choose a branch");
                    return;
                }
            }
        }
        self.end_direction();
    }

    fn end_direction(&mut self) {
        self.direction.start = None;
        self.direction.hint = None;
        self.direction.preview = None;
    }

    pub(crate) fn direction_right_click(&mut self, p: Pointer) {
        let Some(id) = self.map().track_id_at(p.cell.gx, p.cell.gy) else {
            return;
        };
        self.commit("Clear directions", |map| map.clear_preferred_directions(id));
    }

    pub(crate) fn direction_tool_marks(&self, marks: &mut GestureMarks) {
        let direction = &self.direction;
        let Some(start) = direction.start else { return };
        let erasing = direction.mode == DirectionMode::Erase;
        let start_colour = if erasing {
            START_ERASE_COLOUR
        } else {
            START_COLOUR
        };
        marks.outlines.push((start, start_colour));
        let Some((end, legs)) = &direction.preview else {
            return;
        };
        let end_colour = if legs.is_some() {
            END_COLOUR
        } else {
            INVALID_COLOUR
        };
        marks.outlines.push((*end, end_colour));
        if let Some(legs) = legs {
            marks.route_legs.clone_from(legs);
            if erasing {
                marks.route_colour = PREVIEW_ERASE_COLOUR;
            }
        }
    }

    /// Changes what the next route does, which gives up one half made.
    pub fn set_direction_mode(&mut self, mode: DirectionMode) {
        self.direction.mode = mode;
        self.end_direction();
    }
}

#[cfg(test)]
mod tests;
