//! Spreading a name over the cells of a station, and finding one for a new element.

use super::ids::{NamedRef, TextId};
use super::rail_map::RailMap;
use crate::elements::Font;
use crate::track::TrackKind;

/// Above, below, right and left.
const NEIGHBOR_CELLS: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];

/// Names beside a new element that the user has to choose between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameChoice {
    /// The labels in the order their cells were looked at, with what each reads.
    pub options: Vec<(TextId, String)>,
}

impl NameChoice {
    /// The label to link for the chosen reading.
    pub fn pick(&self, chosen: &str) -> Option<TextId> {
        // why: when two labels read the same, the later one wins, matching the historical picker.
        self.options
            .iter()
            .rev()
            .find(|(_, name)| name == chosen)
            .map(|&(id, _)| id)
    }
}

/// What looking for a neighbour's name came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Naming {
    Unchanged,
    Linked(TextId),
    /// why: nothing is named until the caller picks one and passes it to
    /// `link_local_text`, so no prompt has to be answered in the middle of an edit.
    Choose(NameChoice),
}

impl RailMap {
    fn station_piece_needs_name(&self, x: i32, y: i32) -> bool {
        if let Some(id) = self.track_id_at(x, y)
            && let Some(track) = self.track(id)
        {
            // why: a bridge is named without a platform.
            let station = track.kind() == TrackKind::BridgeUnderpass || track.has_platform();
            return station && !self.is_named(NamedRef::Track(id));
        }
        self.concourse_at(x, y)
            .is_some_and(|id| !self.is_named(NamedRef::Concourse(id)))
    }

    /// why: a named location can sit on track that could take a platform, and its name goes to other named locations, not to stations. A bridge belongs to a station without a platform.
    fn is_station_piece(&self, x: i32, y: i32) -> bool {
        self.track_at(x, y)
            .is_some_and(|t| t.kind() == TrackKind::BridgeUnderpass || t.has_platform())
            || self.concourse_at(x, y).is_some()
    }

    fn named_location_needs_name(&self, x: i32, y: i32) -> bool {
        self.named_location_at(x, y)
            .is_some_and(|id| !self.is_named(NamedRef::NamedLocation(id)))
    }

    fn name_cell(&mut self, x: i32, y: i32, text: TextId) {
        if let Some(id) = self.track_id_at(x, y)
            && let Some(track) = self.track(id)
        {
            let unnamed_bridge =
                track.kind() == TrackKind::BridgeUnderpass && !self.is_named(NamedRef::Track(id));
            if unnamed_bridge || track.has_platform() {
                self.set_name(NamedRef::Track(id), Some(text));
            }
        }
        let others = [
            self.concourse_at(x, y).map(NamedRef::Concourse),
            self.named_location_at(x, y).map(NamedRef::NamedLocation),
        ];
        for element in others.into_iter().flatten() {
            if !self.is_named(element) {
                self.set_name(element, Some(text));
            }
        }
    }

    fn unnamed_neighbours(&self, x: i32, y: i32) -> Vec<(i32, i32)> {
        let station = self.is_station_piece(x, y);
        NEIGHBOR_CELLS
            .iter()
            .filter_map(|&(dx, dy)| self.neighbor_cell(x, y, dx, dy))
            .filter(|&(nx, ny)| {
                if station {
                    self.station_piece_needs_name(nx, ny)
                } else {
                    self.named_location_needs_name(nx, ny)
                }
            })
            .collect()
    }

    /// Gives a label to the element at a cell and to the unnamed ones that touch it.
    pub fn link_local_text(&mut self, x: i32, y: i32, text: TextId) {
        if !self.has_element_at(x, y) || self.text(text).is_none() {
            return;
        }
        // why: a list of cells rather than recursion, because one name can spread over a filled area of thousands of cells and overflow the stack.
        let mut pending = vec![(x, y)];
        while let Some((x, y)) = pending.pop() {
            self.name_cell(x, y, text);
            pending.extend(self.unnamed_neighbours(x, y));
        }
    }

    fn neighbour_texts(&self, x: i32, y: i32, named_location: bool) -> Vec<TextId> {
        let mut texts = Vec::new();
        for (dx, dy) in NEIGHBOR_CELLS {
            let Some((nx, ny)) = self.neighbor_cell(x, y, dx, dy) else {
                continue;
            };
            let text = if named_location {
                self.named_location_at(nx, ny)
                    .and_then(|id| self.name_of(NamedRef::NamedLocation(id)))
            } else {
                self.track_id_at(nx, ny)
                    .and_then(|id| self.name_of(NamedRef::Track(id)))
                    .or_else(|| {
                        self.concourse_at(nx, ny)
                            .and_then(|id| self.name_of(NamedRef::Concourse(id)))
                    })
            };
            // why: a station several cells across puts the same label on more than one side.
            if let Some(text) = text
                && !texts.contains(&text)
            {
                texts.push(text);
            }
        }
        texts
    }

    pub fn link_new_element_to_text(&mut self, x: i32, y: i32) -> Naming {
        let named_location = self.named_location_at(x, y).is_some();
        let options: Vec<(TextId, String)> = self
            .neighbour_texts(x, y, named_location)
            .into_iter()
            .filter_map(|id| Some((id, self.text(id)?.readable_text().to_owned())))
            .collect();
        let Some((_, first)) = options.first() else {
            return Naming::Unchanged;
        };
        let agreed = options.iter().all(|(_, name)| name == first);
        let choice = NameChoice { options };
        // why: between two names with no choice made, the new element stays unnamed; the names beside it belong to other elements.
        if !agreed {
            return Naming::Choose(choice);
        }
        let Some(text) = choice.options.last().map(|&(id, _)| id) else {
            return Naming::Unchanged;
        };
        self.link_local_text(x, y, text);
        Naming::Linked(text)
    }

    /// Makes a label from what the user typed and links it from a cell.
    pub fn create_add_link_text(
        &mut self,
        x: i32,
        y: i32,
        typed: &str,
        ok: bool,
        font: Font,
    ) -> Option<TextId> {
        if typed.is_empty() || typed.starts_with(' ') || !ok {
            return None;
        }
        let id = self.create_add_text(f64::from(x), f64::from(y), typed, font);
        self.link_local_text(x, y, id);
        Some(id)
    }

    /// Changes what a label reads, or removes it if nothing was accepted.
    pub fn change_delete_text(&mut self, id: TextId, typed: &str, ok: bool) {
        if typed.is_empty() || typed.starts_with(' ') || !ok {
            self.delete_text(id);
        } else {
            self.edit_text(id, |text| text.set_readable_text(typed));
        }
    }
}
