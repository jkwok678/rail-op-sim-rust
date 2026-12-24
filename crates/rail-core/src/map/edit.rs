//! Adding, naming, moving and deleting elements.

use std::sync::Arc;

use super::ids::{
    ConcourseId, ElementRef, NamedLocationId, NamedRef, ParapetId, PictureId, TextId, TrackId,
};
use super::pictures::{
    InvalidPictureError, Picture, PictureImage, is_same_image, picture_total_problem,
};
use super::rail_map::RailMap;
use super::store::{Change, TrackSlot};
use super::text_linking::Naming;
use crate::elements::{Concourse, Font, NamedLocation, Parapet, Text};
use crate::enums::ParapetType;
use crate::error::RailwayError;
use crate::track::{Track, TrackData};

impl RailMap {
    /// Adds a piece. Adding the piece already there returns it unchanged.
    pub fn add_track(&mut self, data: TrackData, x: i32, y: i32) -> Result<TrackId, RailwayError> {
        match self.element_at(x, y) {
            Some(ElementRef::Track(id)) => {
                // why: a repeat of the same track is a no-op; a different element at the cell is a conflict.
                if self
                    .track(id)
                    .is_some_and(|t| t.subtype() == data.subtype())
                {
                    Ok(id)
                } else {
                    Err(RailwayError::ElementAlreadyExists { x, y })
                }
            }
            Some(_) => Err(RailwayError::NonTrackElementExists { x, y }),
            None => {
                let id = TrackId(self.new_id());
                let slot = TrackSlot {
                    track: Track::new(data, x, y),
                    text: None,
                    partner: None,
                    riding: None,
                };
                self.write(Change::Track(id, Some(Box::new(slot))));
                self.after_track_topology_change();
                Ok(id)
            }
        }
    }

    pub fn can_add_named_location(&self, x: i32, y: i32) -> bool {
        if self.has_element_excluding_track(x, y) {
            return false;
        }
        let Some(track) = self.track_at(x, y) else {
            return true;
        };
        track.subtype().can_add_named_location()
            && !track.has_platform()
            && !track.has_level_crossing()
    }

    /// Adds a named location without giving it a neighbour's name.
    pub fn add_named_location(&mut self, x: i32, y: i32) -> Option<NamedLocationId> {
        if !self.can_add_named_location(x, y) {
            return None;
        }
        let track = self.track_id_at(x, y);
        let id = NamedLocationId(self.new_id());
        let element = NamedLocation { x, y, text: None };
        self.write(Change::NamedLocation(id, Some(element)));
        if let Some(track) = track {
            self.edit_slot(track, |slot| slot.riding = Some(id));
        }
        Some(id)
    }

    pub fn create_add_named_location(&mut self, x: i32, y: i32) -> Naming {
        self.add_named_location(x, y);
        self.link_new_element_to_text(x, y)
    }

    /// Adds a concourse to an empty cell, without giving it a neighbour's name.
    pub fn add_concourse(&mut self, x: i32, y: i32) -> Option<ConcourseId> {
        if self.has_element_at(x, y) {
            return None;
        }
        let id = ConcourseId(self.new_id());
        let element = Concourse { x, y, text: None };
        self.write(Change::Concourse(id, Some(element)));
        Some(id)
    }

    // why: the name is looked for even on a taken cell, so whatever is there can
    // take a neighbour's name, as in the web app.
    pub fn create_add_concourse(&mut self, x: i32, y: i32) -> Naming {
        self.add_concourse(x, y);
        self.link_new_element_to_text(x, y)
    }

    pub fn add_parapet(&mut self, parapet_type: ParapetType, x: i32, y: i32) -> Option<ParapetId> {
        if self.has_element_at(x, y) {
            return None;
        }
        let id = ParapetId(self.new_id());
        let element = Parapet { x, y, parapet_type };
        self.write(Change::Parapet(id, Some(element)));
        Some(id)
    }

    pub fn add_text(&mut self, text: Text) -> TextId {
        let id = TextId(self.new_id());
        self.write(Change::Text(id, Some(text)));
        id
    }

    pub fn create_add_text(
        &mut self,
        x: f64,
        y: f64,
        readable_text: impl Into<String>,
        font: Font,
    ) -> TextId {
        self.add_text(Text::new(x, y, readable_text, font))
    }

    /// Changes a label in place. Returns false for an id with no label.
    pub fn edit_text(&mut self, id: TextId, edit: impl FnOnce(&mut Text)) -> bool {
        let Some(mut text) = self.text(id).cloned() else {
            return false;
        };
        edit(&mut text);
        self.write(Change::Text(id, Some(text)));
        true
    }

    pub fn move_text(&mut self, id: TextId, x: f64, y: f64) -> bool {
        self.edit_text(id, |text| text.move_to(x, y))
    }

    /// Removes a label, and takes it off everything that carried it.
    pub fn delete_text(&mut self, id: TextId) -> bool {
        if self.text(id).is_none() {
            return false;
        }
        self.delete_text_from_all_elements(id);
        self.write(Change::Text(id, None));
        true
    }

    fn carriers(&self, id: TextId) -> Vec<NamedRef> {
        let tracks = self.store.tracks().filter(|(_, s)| s.text == Some(id));
        let locations = self.named_locations().filter(|(_, e)| e.text == Some(id));
        let concourses = self.concourses().filter(|(_, e)| e.text == Some(id));
        tracks
            .map(|(track, _)| NamedRef::Track(track))
            .chain(locations.map(|(location, _)| NamedRef::NamedLocation(location)))
            .chain(concourses.map(|(concourse, _)| NamedRef::Concourse(concourse)))
            .collect()
    }

    pub fn delete_text_from_all_elements(&mut self, id: TextId) {
        for element in self.carriers(id) {
            self.set_name(element, None);
        }
    }

    /// why: a name with nothing left to name would stay on the map as a label that belongs to nothing.
    pub fn delete_text_if_unused(&mut self, id: TextId) {
        if self.carriers(id).is_empty() {
            self.delete_text(id);
        }
    }

    /// Names or unnames an element. A label that is not on the map is refused.
    pub fn set_name(&mut self, element: NamedRef, text: Option<TextId>) -> bool {
        if text.is_some_and(|id| self.text(id).is_none()) {
            return false;
        }
        match element {
            NamedRef::Track(id) => self.edit_slot(id, |slot| slot.text = text),
            NamedRef::NamedLocation(id) => {
                let Some(&old) = self.named_location(id) else {
                    return false;
                };
                self.write(Change::NamedLocation(
                    id,
                    Some(NamedLocation { text, ..old }),
                ));
                true
            }
            NamedRef::Concourse(id) => {
                let Some(&old) = self.concourse(id) else {
                    return false;
                };
                self.write(Change::Concourse(id, Some(Concourse { text, ..old })));
                true
            }
        }
    }

    fn delete_name_of(&mut self, element: NamedRef) {
        if let Some(text) = self.name_of(element) {
            self.delete_text(text);
        }
    }

    pub fn delete_element(&mut self, x: i32, y: i32) -> bool {
        let Some(element) = self.element_at(x, y) else {
            return false;
        };
        match element {
            ElementRef::Track(id) => {
                // why: the name sits on the track the user sees, so it is removed first and the track stays.
                if let Some(riding) = self.riding_location(id) {
                    self.delete_name_of(NamedRef::NamedLocation(riding));
                    self.write(Change::NamedLocation(riding, None));
                    self.edit_slot(id, |slot| slot.riding = None);
                } else {
                    self.delete_name_of(NamedRef::Track(id));
                    if let Some(partner) = self.linked_partner(id) {
                        self.disconnect_linked_tracks(id, partner);
                    }
                    self.write(Change::Track(id, None));
                    self.after_track_topology_change();
                }
            }
            ElementRef::NamedLocation(id) => {
                self.delete_name_of(NamedRef::NamedLocation(id));
                self.write(Change::NamedLocation(id, None));
            }
            ElementRef::Concourse(id) => {
                self.delete_name_of(NamedRef::Concourse(id));
                self.write(Change::Concourse(id, None));
            }
            ElementRef::Parapet(id) => self.write(Change::Parapet(id, None)),
        }
        true
    }

    /// why: the same file picked twice is a new object with the same data, and must be kept once.
    pub fn add_picture(
        &mut self,
        image: Arc<PictureImage>,
        x: f64,
        y: f64,
    ) -> Result<PictureId, InvalidPictureError> {
        let images = self.picture_images();
        let known = images.iter().find(|other| is_same_image(other, &image));
        let image = match known {
            Some(known) => Arc::clone(known),
            None => {
                let all = images.iter().chain([&image]).map(Arc::as_ref);
                if let Some(problem) = picture_total_problem(all) {
                    return Err(InvalidPictureError(problem));
                }
                image
            }
        };
        let id = PictureId(self.new_id());
        self.write(Change::Picture(id, Some(Picture::new(image, x, y))));
        Ok(id)
    }

    pub fn move_picture(&mut self, id: PictureId, x: f64, y: f64) -> bool {
        let Some(mut picture) = self.picture(id).cloned() else {
            return false;
        };
        picture.move_to(x, y);
        self.write(Change::Picture(id, Some(picture)));
        true
    }

    pub fn delete_picture(&mut self, id: PictureId) -> bool {
        let found = self.picture(id).is_some();
        if found {
            self.write(Change::Picture(id, None));
        }
        found
    }
}
