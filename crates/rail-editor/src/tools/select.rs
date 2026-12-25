//! Selecting, and the piece picked up by cut, copy and paste.

use std::sync::Arc;

use rail_core::{
    map::{
        AreaValues, MapArea, MapPiece, RailMap, SerializedMap, TrackId,
        area::{
            allow_both_directions, area_of_piece, copy_area, count_pieces, delete_area, move_area,
            place_piece, set_area_values, turn_piece, turn_point,
        },
    },
    timetable::Cell,
    track::{SignalAspect, Turn},
};

use crate::{
    Editor,
    marks::{GestureMarks, INVALID_COLOUR, START_COLOUR},
    naming::{NameableKind, name_at, nameable_kind_at, set_element_name},
    pointer::{Button, Pointer, Release},
    tools::{Tool, section::SectionEdit},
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

/// What a cell offers to select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedElement {
    /// The track of the cell, which is what gets picked, holding the most to edit.
    pub track: Option<TrackId>,
    /// What to call an element that has no track.
    pub place: Option<&'static str>,
    /// The kind that can be named here and its name, empty while it has none.
    pub name: Option<(NameableKind, String)>,
}

/// What is at a cell, or `None` for empty ground.
pub fn describe_element(map: &RailMap, cell: Cell) -> Option<SelectedElement> {
    let Cell { gx, gy } = cell;
    let track = map.track_id_at(gx, gy);
    let place = if track.is_some() {
        None
    } else if map.named_location_at(gx, gy).is_some() {
        Some("Named Location")
    } else if map.concourse_at(gx, gy).is_some() {
        Some("Concourse")
    } else if map.parapet_at(gx, gy).is_some() {
        Some("Parapet")
    } else {
        return None;
    };
    let name =
        nameable_kind_at(map, gx, gy).and_then(|kind| Some((kind, name_at(map, gx, gy, kind)?)));
    Some(SelectedElement { track, place, name })
}

/// why: only the area under a piece is cleared for it, so anything outside its size would land on what is there. Labels may lie anywhere.
fn fits_its_size(piece: &MapPiece) -> bool {
    let SerializedMap {
        tracks,
        named_locations,
        concourses,
        parapets,
        ..
    } = &piece.contents;
    let inside = |x: i32, y: i32| (0..piece.width).contains(&x) && (0..piece.height).contains(&y);
    let linked = |v: f64, size: i32| v >= 0.0 && v < f64::from(size) && v.fract() == 0.0;
    piece.width > 0
        && piece.height > 0
        && tracks.iter().all(|t| {
            inside(t.x, t.y)
                && t.linked_to
                    .is_none_or(|[x, y]| linked(x, piece.width) && linked(y, piece.height))
        })
        && named_locations
            .iter()
            .chain(concourses)
            .all(|e| inside(e.x, e.y))
        && parapets.iter().all(|p| inside(p.x, p.y))
}

fn offset(cell: Cell, by: (i32, i32)) -> (i32, i32) {
    (cell.gx.saturating_sub(by.0), cell.gy.saturating_sub(by.1))
}

fn drawn(piece: &MapPiece) -> Option<Arc<RailMap>> {
    RailMap::from_serialized(&piece.contents).ok().map(Arc::new)
}

impl Editor {
    pub(crate) fn select_down(&mut self, p: Pointer) {
        self.select.drag = None;
        if self.held.is_none() && p.button == Button::Primary {
            self.select.drag = Some((p.cell, None));
        }
    }

    /// Whether the tool holds the pointer.
    pub(crate) fn select_move(&mut self, p: Pointer) -> bool {
        if self.held.is_some() {
            self.hold_at(p.cell);
            return true;
        }
        match self.select.drag {
            None => false,
            // why: no corner yet means the press may still be a click, which must not replace the selection with an area.
            Some((_, None)) if !p.dragged => false,
            Some(_) => {
                self.drag_area_to(p.cell);
                true
            }
        }
    }

    /// Whether that was all there is to do about this release.
    pub(crate) fn select_release(&mut self, p: Pointer, how: Release) -> bool {
        if how == Release::Drag {
            self.drag_area_to(p.cell);
        }
        // why: a drag brought back to where it began has drawn an area, so it is no longer a click.
        self.select
            .drag
            .take()
            .is_some_and(|(_, corner)| corner.is_some())
    }

    pub(crate) fn select_click(&mut self, p: Pointer) {
        if self.held.is_some() {
            self.place_held(p.cell);
        } else {
            self.selected_element = describe_element(self.map(), p.cell).map(|_| p.cell);
            self.selected_area = None;
        }
    }

    pub(crate) fn select_right_click(&mut self) {
        self.drop_piece();
    }

    /// Drops a gesture whose elements may be about to go, for an undo or a load.
    pub(crate) fn reset_select(&mut self) {
        self.select.drag = None;
        self.held = None;
        self.selected_area = None;
    }

    /// Clears a selected element that an undo took away.
    pub(crate) fn recheck_selection(&mut self) {
        if let Some(cell) = self.selected_element
            && describe_element(self.map(), cell).is_none()
        {
            self.selected_element = None;
        }
    }

    pub(crate) fn select_marks(&self, marks: &mut GestureMarks) {
        if let Some(cell) = self.selected_element {
            marks.outlines.push((cell, START_COLOUR));
        }
        if let Some(area) = self.selected_area {
            marks.areas.push((area, START_COLOUR));
        }
        if let Some(held) = &self.held {
            let area = area_of_piece(&held.piece, (held.at.gx, held.at.gy));
            let colour = if held.replaced > 0 {
                INVALID_COLOUR
            } else {
                START_COLOUR
            };
            marks.areas.push((area, colour));
            marks.dimmed = held.original;
        }
    }

    /// Picks up the selected area, leaving the original dimmed until it is placed. Returns the piece for the clipboard.
    pub fn cut_selection(&mut self) -> Option<MapPiece> {
        self.pick_up_area(true)
    }

    pub fn copy_selection(&mut self) -> Option<MapPiece> {
        self.pick_up_area(false)
    }

    /// The piece that paste picks up, which turning a held piece turns with it.
    pub fn copied_piece(&self) -> Option<&MapPiece> {
        self.select.copied.as_ref().map(|(piece, _)| piece)
    }

    /// Picks up `from_clipboard` if another window put it there, and otherwise what was copied last here.
    pub fn paste(&mut self, from_clipboard: Option<MapPiece>) {
        // why: a piece in hand stays there, or cut, paste and click would turn a move into a copy.
        if !self.editable() || self.held.is_some() {
            return;
        }
        // why: one that cannot be built would otherwise stay and fail at every paste.
        let sound = from_clipboard.filter(|piece| fits_its_size(piece) && drawn(piece).is_some());
        if let Some(piece) = sound {
            // why: where it lay in the other railway means nothing in this one.
            self.select.copied = Some((piece, Cell { gx: 0, gy: 0 }));
        }
        let Some((piece, at)) = self.select.copied.clone() else {
            return;
        };
        if self.tool() != Tool::Select {
            self.set_tool(Tool::Select);
        }
        self.pick_up(piece, at, None);
    }

    /// Mirrors or rotates the held piece, or else the selected area.
    pub fn turn_selection(&mut self, turn: Turn) {
        if self.held.is_some() {
            self.turn_held(turn);
        } else if let Some(area) = self.selected_area {
            self.turn_area(area, turn);
        }
    }

    /// Lets go of the held piece without placing it.
    pub fn drop_piece(&mut self) {
        self.held = None;
    }

    /// Removes the selected area or the selected element.
    pub fn delete_selection(&mut self) {
        if let Some(area) = self.selected_area {
            self.commit("Delete area", |map| delete_area(map, area));
            self.selected_area = None;
            self.select.drag = None;
        } else if let Some(cell) = self.selected_element {
            self.delete_cell(cell);
        }
    }

    pub fn apply_area_values(&mut self, values: AreaValues) {
        if let Some(area) = self.selected_area {
            self.commit("Change speed & length", |map| {
                set_area_values(map, area, values);
            });
        }
    }

    pub fn allow_both_directions(&mut self) {
        let Some(area) = self.selected_area else {
            return;
        };
        if !self.report().connected {
            return;
        }
        self.commit("Allow both directions", |map| {
            allow_both_directions(map, area);
        });
        // why: the arrows are the only sign on the map that anything happened.
        self.show_directions = true;
    }

    pub fn apply_element_edit(&mut self, edit: ElementEdit) {
        let Some(Cell { gx, gy }) = self.selected_element else {
            return;
        };
        self.commit("Edit element", |map| {
            let kind = nameable_kind_at(map, gx, gy);
            if let Some(id) = map.track_id_at(gx, gy) {
                if let Some(values) = edit.speed_and_length {
                    map.set_main_speed(id, values.main_speed);
                    map.set_main_length(id, values.main_length);
                    if let Some(speed) = values.secondary_speed {
                        map.set_secondary_speed(id, speed);
                    }
                    if let Some(length) = values.secondary_length {
                        map.set_secondary_length(id, length);
                    }
                }
                if let Some(aspect) = edit.aspect {
                    map.set_aspect(id, aspect);
                }
            }
            if let (Some(kind), Some(name)) = (kind, &edit.name) {
                set_element_name(map, gx, gy, kind, name.trim());
            }
        });
    }

    fn drag_area_to(&mut self, cell: Cell) {
        let Some((press, corner)) = &mut self.select.drag else {
            return;
        };
        if *corner == Some(cell) {
            return;
        }
        *corner = Some(cell);
        self.selected_area = Some(MapArea::between(press.gx, press.gy, cell.gx, cell.gy));
        self.selected_element = None;
    }

    fn pick_up_area(&mut self, cut: bool) -> Option<MapPiece> {
        let area = self.selected_area?;
        // why: placing an empty piece would only erase what it lands on.
        if count_pieces(self.map(), area, None) == 0 {
            return None;
        }
        let at = Cell {
            gx: area.left,
            gy: area.bottom,
        };
        let copied = copy_area(self.map(), area, false);
        self.select.copied = Some((copied.clone(), at));
        if cut {
            self.pick_up(copy_area(self.map(), area, true), at, Some(area));
        } else {
            self.pick_up(copied.clone(), at, None);
        }
        Some(copied)
    }

    fn pick_up(&mut self, piece: MapPiece, at: Cell, original: Option<MapArea>) {
        self.select.drag = None;
        self.drop_piece();
        let Some(map) = drawn(&piece) else {
            return;
        };
        let under = area_of_piece(&piece, (at.gx, at.gy));
        let grabbed = match self.pointer {
            Some(p) if under.contains(f64::from(p.gx), f64::from(p.gy)) => {
                offset(p, (at.gx, at.gy))
            }
            _ => (piece.width / 2, piece.height / 2),
        };
        let at = self.pointer.map_or(at, |p| {
            let (gx, gy) = offset(p, grabbed);
            Cell { gx, gy }
        });
        let replaced = count_pieces(self.map(), area_of_piece(&piece, (at.gx, at.gy)), original);
        // why: the held piece uses the same corner as the panel of a selected element.
        self.selected_element = None;
        self.held = Some(Held {
            piece,
            map,
            at,
            original,
            replaced,
            grabbed,
            turned: false,
        });
    }

    fn hold_at(&mut self, cell: Cell) {
        let railway = Arc::clone(self.map());
        let Some(held) = &mut self.held else {
            return;
        };
        let (gx, gy) = offset(cell, held.grabbed);
        let at = Cell { gx, gy };
        if at == held.at {
            return;
        }
        held.at = at;
        held.replaced = count_pieces(
            &railway,
            area_of_piece(&held.piece, (gx, gy)),
            held.original,
        );
    }

    fn turn_held(&mut self, turn: Turn) {
        let railway = Arc::clone(self.map());
        let Some(held) = &mut self.held else {
            return;
        };
        let piece = turn_piece(&held.piece, turn);
        let Some(map) = drawn(&piece) else {
            return;
        };
        // why: about the grabbed cell, so the same part of the piece stays under the pointer.
        let grabbed = turn_point(held.grabbed, (held.piece.width, held.piece.height), turn);
        held.at = Cell {
            gx: held.at.gx.saturating_add(held.grabbed.0 - grabbed.0),
            gy: held.at.gy.saturating_add(held.grabbed.1 - grabbed.1),
        };
        held.grabbed = grabbed;
        held.piece = piece;
        held.map = map;
        held.turned = true;
        held.replaced = count_pieces(
            &railway,
            area_of_piece(&held.piece, (held.at.gx, held.at.gy)),
            held.original,
        );
        // why: the piece in hand always came from the last copy, so pasting again gives what was placed.
        if let Some((copied, _)) = &mut self.select.copied {
            *copied = turn_piece(copied, turn);
        }
    }

    fn turn_area(&mut self, area: MapArea, turn: Turn) {
        let piece = turn_piece(&copy_area(self.map(), area, true), turn);
        if piece.width == area.right - area.left + 1 {
            let moved = self.commit("Turn area", |map| {
                move_area(map, area, (area.left, area.bottom), &piece)
            });
            if let Err(error) = moved {
                self.problem = Some(error.to_string());
            }
            return;
        }
        // why: the new shape covers cells outside the area, so the author chooses where it goes.
        if self.cut_selection().is_some() {
            self.turn_held(turn);
        }
    }

    fn place_held(&mut self, cell: Cell) {
        let Some(held) = self.held.take() else {
            return;
        };
        let at = offset(cell, held.grabbed);
        let area = area_of_piece(&held.piece, at);
        match held.original {
            None => {
                let pasted = self.commit("Paste area", |map| place_piece(map, &held.piece, at));
                if let Err(error) = pasted {
                    self.problem = Some(error.to_string());
                    return;
                }
            }
            Some(original) if held.turned || (original.left, original.bottom) != at => {
                let moved =
                    self.commit("Move area", |map| move_area(map, original, at, &held.piece));
                if let Err(error) = moved {
                    self.problem = Some(error.to_string());
                }
            }
            Some(_) => {}
        }
        self.selected_area = Some(area);
        self.selected_element = None;
    }
}

#[cfg(test)]
mod tests;
