//! The railway as a whole, and what can be asked of it.

use std::sync::Arc;

use super::home_view::HomeView;
use super::ids::{
    ConcourseId, ElementRef, NamedLocationId, NamedRef, ParapetId, PictureId, TextId, TrackId,
};
use super::pictures::{Picture, PictureImage, images_of};
use super::store::{Change, Store};
use crate::elements::{Concourse, NamedLocation, Parapet, Text};
use crate::track::{Track, TrackKind};

const DEFAULT_IMAGE_SIZE: f64 = 16.0;

#[derive(Debug, Clone)]
pub struct RailMap {
    pub(super) store: Store,
    next_id: u64,
    image_size: f64,
    pub(super) revalidate_depth: u32,
    /// What would undo the edit under way, oldest first, while one is recorded.
    pub(super) recording: Option<Vec<Change>>,
}

impl Default for RailMap {
    fn default() -> Self {
        Self::new()
    }
}

impl RailMap {
    pub fn new() -> Self {
        Self {
            store: Store::default(),
            next_id: 0,
            image_size: DEFAULT_IMAGE_SIZE,
            revalidate_depth: 0,
            recording: None,
        }
    }

    pub(super) fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub(super) fn write(&mut self, change: Change) {
        if self.recording.is_none() {
            self.store.apply(change);
        } else if !self.store.holds(&change) {
            let back = self.store.apply(change);
            self.recording.get_or_insert_default().push(back);
        }
    }

    /// The step in cells from one element to its neighbour.
    pub fn image_size(&self) -> f64 {
        self.image_size
    }

    pub fn set_image_size(&mut self, size: f64) {
        self.image_size = size;
    }

    /// The cell `dx`, `dy` steps away, if there is such a cell.
    pub(super) fn neighbor_cell(&self, x: i32, y: i32, dx: i32, dy: i32) -> Option<(i32, i32)> {
        let step = self.image_size;
        if step.fract() != 0.0 || step.abs() > f64::from(i32::MAX) {
            return None;
        }
        let step = step as i32;
        Some((
            x.checked_add(dx.checked_mul(step)?)?,
            y.checked_add(dy.checked_mul(step)?)?,
        ))
    }

    /// why: `None` when none was saved, and the whole railway is shown instead.
    pub fn home(&self) -> Option<HomeView> {
        self.store.home()
    }

    pub fn set_home(&mut self, home: Option<HomeView>) {
        if self.home() != home {
            self.write(Change::Home(home));
        }
    }

    pub fn total_track(&self) -> usize {
        self.store.track_count()
    }

    pub fn clear_all(&mut self) {
        self.store.clear();
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.store.track(id).map(|slot| &slot.track)
    }

    /// Every piece, kind by kind in the order the kinds were first added.
    pub fn tracks(&self) -> impl Iterator<Item = (TrackId, &Track)> {
        self.store.tracks().map(|(id, slot)| (id, &slot.track))
    }

    pub fn tracks_of_kind(&self, kind: TrackKind) -> impl Iterator<Item = (TrackId, &Track)> {
        self.store
            .tracks_of_kind(kind)
            .map(|(id, slot)| (id, &slot.track))
    }

    /// The other end of a linked track.
    pub fn linked_partner(&self, id: TrackId) -> Option<TrackId> {
        self.store.track(id)?.partner
    }

    pub fn is_linked(&self, id: TrackId) -> bool {
        self.linked_partner(id).is_some()
    }

    /// The named location that sits on this piece.
    pub fn riding_location(&self, id: TrackId) -> Option<NamedLocationId> {
        self.store.track(id)?.riding
    }

    pub fn element_at(&self, x: i32, y: i32) -> Option<ElementRef> {
        self.store.element_at((x, y))
    }

    pub fn has_element_at(&self, x: i32, y: i32) -> bool {
        self.element_at(x, y).is_some()
    }

    pub fn track_id_at(&self, x: i32, y: i32) -> Option<TrackId> {
        match self.element_at(x, y)? {
            ElementRef::Track(id) => Some(id),
            _ => None,
        }
    }

    pub fn track_at(&self, x: i32, y: i32) -> Option<&Track> {
        self.track(self.track_id_at(x, y)?)
    }

    pub fn has_track_at(&self, x: i32, y: i32) -> bool {
        self.track_id_at(x, y).is_some()
    }

    /// The piece at a cell, if its kind can have platforms.
    pub fn platform_track_at(&self, x: i32, y: i32) -> Option<TrackId> {
        let id = self.track_id_at(x, y)?;
        self.track(id)?.kind().supports_platforms().then_some(id)
    }

    pub fn has_element_excluding_track(&self, x: i32, y: i32) -> bool {
        match self.element_at(x, y) {
            Some(ElementRef::Track(id)) => self.riding_location(id).is_some(),
            found => found.is_some(),
        }
    }

    pub fn named_location_at(&self, x: i32, y: i32) -> Option<NamedLocationId> {
        match self.element_at(x, y)? {
            ElementRef::NamedLocation(id) => Some(id),
            ElementRef::Track(id) => self.riding_location(id),
            ElementRef::Concourse(_) | ElementRef::Parapet(_) => None,
        }
    }

    pub fn concourse_at(&self, x: i32, y: i32) -> Option<ConcourseId> {
        match self.element_at(x, y)? {
            ElementRef::Concourse(id) => Some(id),
            _ => None,
        }
    }

    pub fn parapet_at(&self, x: i32, y: i32) -> Option<&Parapet> {
        match self.element_at(x, y)? {
            ElementRef::Parapet(id) => self.parapet(id),
            _ => None,
        }
    }

    /// What a name given at this cell would belong to.
    pub fn named_element_at(&self, x: i32, y: i32) -> Option<NamedRef> {
        match self.element_at(x, y)? {
            ElementRef::Track(id) => Some(
                self.riding_location(id)
                    .map_or(NamedRef::Track(id), NamedRef::NamedLocation),
            ),
            ElementRef::NamedLocation(id) => Some(NamedRef::NamedLocation(id)),
            ElementRef::Concourse(id) => Some(NamedRef::Concourse(id)),
            ElementRef::Parapet(_) => None,
        }
    }

    pub fn name_of(&self, element: NamedRef) -> Option<TextId> {
        match element {
            NamedRef::Track(id) => self.store.track(id)?.text,
            NamedRef::NamedLocation(id) => self.named_location(id)?.text,
            NamedRef::Concourse(id) => self.concourse(id)?.text,
        }
    }

    pub fn is_named(&self, element: NamedRef) -> bool {
        self.name_of(element).is_some()
    }

    pub fn named_location(&self, id: NamedLocationId) -> Option<&NamedLocation> {
        self.store.named_locations().get(&id)
    }

    pub fn named_locations(&self) -> impl Iterator<Item = (NamedLocationId, &NamedLocation)> {
        self.store.named_locations().iter().map(|(&id, e)| (id, e))
    }

    pub fn concourse(&self, id: ConcourseId) -> Option<&Concourse> {
        self.store.concourses().get(&id)
    }

    pub fn concourses(&self) -> impl Iterator<Item = (ConcourseId, &Concourse)> {
        self.store.concourses().iter().map(|(&id, e)| (id, e))
    }

    pub fn parapet(&self, id: ParapetId) -> Option<&Parapet> {
        self.store.parapets().get(&id)
    }

    pub fn parapets(&self) -> impl Iterator<Item = (ParapetId, &Parapet)> {
        self.store.parapets().iter().map(|(&id, e)| (id, e))
    }

    pub fn text(&self, id: TextId) -> Option<&Text> {
        self.store.texts().get(&id)
    }

    pub fn texts(&self) -> impl Iterator<Item = (TextId, &Text)> {
        self.store.texts().iter().map(|(&id, e)| (id, e))
    }

    /// The first label whose box holds the point.
    pub fn text_at(&self, x: f64, y: f64) -> Option<TextId> {
        self.texts()
            .find(|(_, t)| {
                x >= t.location_x()
                    && x <= t.editable_x()
                    && y >= t.location_y()
                    && y <= t.editable_y()
            })
            .map(|(id, _)| id)
    }

    pub fn picture(&self, id: PictureId) -> Option<&Picture> {
        self.store.pictures().get(&id)
    }

    /// why: later ones are drawn over earlier ones.
    pub fn pictures(&self) -> impl Iterator<Item = (PictureId, &Picture)> {
        self.store.pictures().iter().map(|(&id, e)| (id, e))
    }

    pub fn picture_images(&self) -> Vec<Arc<PictureImage>> {
        images_of(self.store.pictures().values())
    }

    pub fn all_linked_tracks_linked(&self) -> bool {
        let mut linked = self.store.tracks_of_kind(TrackKind::Linked);
        let count = self.store.tracks_of_kind(TrackKind::Linked).count();
        count.is_multiple_of(2) && linked.all(|(_, slot)| slot.partner.is_some())
    }
}
