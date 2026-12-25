//! The slots of the map and the index of its cells.

use std::collections::{BTreeMap, BTreeSet};

use super::home_view::HomeView;
use super::ids::{ConcourseId, ElementRef, NamedLocationId, ParapetId, PictureId, TextId, TrackId};
use super::pictures::Picture;
use crate::elements::{Concourse, NamedLocation, Parapet, Text};
use crate::track::{Track, TrackKind};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct TrackSlot {
    pub track: Track,
    pub text: Option<TextId>,
    /// why: only a linked track has a partner.
    pub partner: Option<TrackId>,
    /// why: RailOS lets a timing point or siding name sit on the track it names,
    /// and neighbours still look that track up by coordinate.
    pub riding: Option<NamedLocationId>,
}

/// One slot with its new contents; `None` empties it.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Change {
    Track(TrackId, Option<Box<TrackSlot>>),
    NamedLocation(NamedLocationId, Option<NamedLocation>),
    Concourse(ConcourseId, Option<Concourse>),
    Parapet(ParapetId, Option<Parapet>),
    Text(TextId, Option<Text>),
    Picture(PictureId, Option<Picture>),
    Home(Option<HomeView>),
}

fn put<K: Ord, V>(table: &mut BTreeMap<K, V>, key: K, value: Option<V>) -> Option<V> {
    match value {
        Some(value) => table.insert(key, value),
        None => table.remove(&key),
    }
}

/// why: everything is private so that `apply` is the only way in, which keeps the
/// index true and leaves one place to record an undo.
#[derive(Debug, Clone, Default)]
pub(super) struct Store {
    tracks: BTreeMap<TrackId, TrackSlot>,
    /// why: kinds stay in the order they were first added, even once emptied, and
    /// the order of the file comes from that.
    kinds: Vec<(TrackKind, BTreeSet<TrackId>)>,
    cells: BTreeMap<(i32, i32), ElementRef>,
    named_locations: BTreeMap<NamedLocationId, NamedLocation>,
    concourses: BTreeMap<ConcourseId, Concourse>,
    parapets: BTreeMap<ParapetId, Parapet>,
    texts: BTreeMap<TextId, Text>,
    pictures: BTreeMap<PictureId, Picture>,
    home: Option<HomeView>,
}

impl Store {
    /// Whether the slot already is as the change would leave it.
    pub fn holds(&self, change: &Change) -> bool {
        match change {
            Change::Track(id, slot) => self.tracks.get(id) == slot.as_deref(),
            Change::NamedLocation(id, value) => self.named_locations.get(id) == value.as_ref(),
            Change::Concourse(id, value) => self.concourses.get(id) == value.as_ref(),
            Change::Parapet(id, value) => self.parapets.get(id) == value.as_ref(),
            Change::Text(id, value) => self.texts.get(id) == value.as_ref(),
            Change::Picture(id, value) => self.pictures.get(id) == value.as_ref(),
            Change::Home(home) => self.home == *home,
        }
    }

    /// Returns the change that would put things back.
    pub fn apply(&mut self, change: Change) -> Change {
        match change {
            Change::Track(id, slot) => {
                Change::Track(id, self.put_track(id, slot.map(|s| *s)).map(Box::new))
            }
            Change::NamedLocation(id, value) => {
                let old = put(&mut self.named_locations, id, value);
                let at = |e: &NamedLocation| (e.x, e.y);
                self.index(
                    ElementRef::NamedLocation(id),
                    old.as_ref().map(at),
                    value.as_ref().map(at),
                );
                Change::NamedLocation(id, old)
            }
            Change::Concourse(id, value) => {
                let old = put(&mut self.concourses, id, value);
                let at = |e: &Concourse| (e.x, e.y);
                self.index(
                    ElementRef::Concourse(id),
                    old.as_ref().map(at),
                    value.as_ref().map(at),
                );
                Change::Concourse(id, old)
            }
            Change::Parapet(id, value) => {
                let old = put(&mut self.parapets, id, value);
                let at = |e: &Parapet| (e.x, e.y);
                self.index(
                    ElementRef::Parapet(id),
                    old.as_ref().map(at),
                    value.as_ref().map(at),
                );
                Change::Parapet(id, old)
            }
            Change::Text(id, value) => Change::Text(id, put(&mut self.texts, id, value)),
            Change::Picture(id, value) => Change::Picture(id, put(&mut self.pictures, id, value)),
            Change::Home(home) => Change::Home(std::mem::replace(&mut self.home, home)),
        }
    }

    fn put_track(&mut self, id: TrackId, slot: Option<TrackSlot>) -> Option<TrackSlot> {
        let place = |s: &TrackSlot| ((s.track.x, s.track.y), s.track.kind());
        let new = slot.as_ref().map(place);
        let old = put(&mut self.tracks, id, slot);
        let before = old.as_ref().map(place);
        if before == new {
            return old;
        }
        if let Some((_, kind)) = before
            && let Some((_, ids)) = self.kinds.iter_mut().find(|(k, _)| *k == kind)
        {
            ids.remove(&id);
        }
        if let Some((_, kind)) = new {
            match self.kinds.iter_mut().find(|(k, _)| *k == kind) {
                Some((_, ids)) => {
                    ids.insert(id);
                }
                None => self.kinds.push((kind, BTreeSet::from([id]))),
            }
        }
        self.index(
            ElementRef::Track(id),
            before.map(|(cell, _)| cell),
            new.map(|(cell, _)| cell),
        );
        old
    }

    /// why: a named location that rides on track is not in the index, so a cell
    /// already taken is left to its owner.
    fn index(&mut self, element: ElementRef, old: Option<(i32, i32)>, new: Option<(i32, i32)>) {
        if let Some(cell) = old
            && self.cells.get(&cell) == Some(&element)
        {
            self.cells.remove(&cell);
        }
        if let Some(cell) = new {
            self.cells.entry(cell).or_insert(element);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn element_at(&self, cell: (i32, i32)) -> Option<ElementRef> {
        self.cells.get(&cell).copied()
    }

    pub fn track(&self, id: TrackId) -> Option<&TrackSlot> {
        self.tracks.get(&id)
    }

    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    pub fn tracks(&self) -> impl Iterator<Item = (TrackId, &TrackSlot)> {
        self.kinds
            .iter()
            .flat_map(|(_, ids)| ids)
            .filter_map(|&id| Some((id, self.tracks.get(&id)?)))
    }

    pub fn tracks_of_kind(&self, kind: TrackKind) -> impl Iterator<Item = (TrackId, &TrackSlot)> {
        self.kinds
            .iter()
            .filter(move |(k, _)| *k == kind)
            .flat_map(|(_, ids)| ids)
            .filter_map(|&id| Some((id, self.tracks.get(&id)?)))
    }

    pub fn named_locations(&self) -> &BTreeMap<NamedLocationId, NamedLocation> {
        &self.named_locations
    }

    pub fn concourses(&self) -> &BTreeMap<ConcourseId, Concourse> {
        &self.concourses
    }

    pub fn parapets(&self) -> &BTreeMap<ParapetId, Parapet> {
        &self.parapets
    }

    pub fn texts(&self) -> &BTreeMap<TextId, Text> {
        &self.texts
    }

    pub fn pictures(&self) -> &BTreeMap<PictureId, Picture> {
        &self.pictures
    }

    pub fn home(&self) -> Option<HomeView> {
        self.home
    }
}
