//! Changes to a piece already on the map, and the pairing of linked tracks.

use super::connectivity::revalidate_preferred_directions;
use super::ids::TrackId;
use super::rail_map::RailMap;
use super::store::{Change, TrackSlot};
use crate::track::{SignalAspect, Track, TrackKind};

impl RailMap {
    pub(super) fn edit_slot(&mut self, id: TrackId, edit: impl FnOnce(&mut TrackSlot)) -> bool {
        let Some(mut slot) = self.store.track(id).cloned() else {
            return false;
        };
        edit(&mut slot);
        self.write(Change::Track(id, Some(Box::new(slot))));
        true
    }

    /// why: private, as a piece handed out whole could be moved to another cell behind the index.
    fn edit_track<R>(&mut self, id: TrackId, edit: impl FnOnce(&mut Track) -> R) -> Option<R> {
        let mut result = None;
        self.edit_slot(id, |slot| result = Some(edit(&mut slot.track)));
        result
    }

    pub fn set_main_speed(&mut self, id: TrackId, speed: f64) {
        self.edit_track(id, |t| t.main_speed = speed);
    }

    pub fn set_main_length(&mut self, id: TrackId, length: f64) {
        self.edit_track(id, |t| t.main_length = length);
    }

    pub fn set_secondary_speed(&mut self, id: TrackId, speed: f64) {
        self.edit_track(id, |t| t.set_secondary_speed(speed));
    }

    pub fn set_secondary_length(&mut self, id: TrackId, length: f64) {
        self.edit_track(id, |t| t.set_secondary_length(length));
    }

    pub fn restore_track_defaults(&mut self, id: TrackId) {
        self.edit_track(id, Track::restore_defaults);
    }

    pub fn set_platform1(&mut self, id: TrackId, on: bool) {
        self.edit_track(id, |t| t.set_platform1(on));
    }

    pub fn set_platform2(&mut self, id: TrackId, on: bool) {
        self.edit_track(id, |t| t.set_platform2(on));
    }

    /// Puts a crossing on the piece itself, with no check of what else is there.
    pub fn set_level_crossing(&mut self, id: TrackId, on: bool) {
        self.edit_track(id, |t| {
            if on {
                t.add_level_crossing();
            } else {
                t.remove_level_crossing();
            }
        });
    }

    pub fn set_aspect(&mut self, id: TrackId, aspect: SignalAspect) {
        self.edit_track(id, |t| t.set_aspect(aspect));
    }

    pub fn add_preferred_direction(&mut self, id: TrackId, entry: u8, exit: u8) -> bool {
        self.edit_track(id, |t| t.add_preferred_direction(entry, exit)) == Some(true)
    }

    pub fn remove_preferred_direction(&mut self, id: TrackId, entry: u8, exit: u8) -> bool {
        self.edit_track(id, |t| t.remove_preferred_direction(entry, exit)) == Some(true)
    }

    pub fn clear_preferred_directions(&mut self, id: TrackId) {
        self.edit_track(id, Track::clear_preferred_directions);
    }

    /// Pairs two linked tracks, each leaving any partner it had. Returns false
    /// unless the two are different linked tracks.
    pub fn connect_linked_tracks(&mut self, first: TrackId, second: TrackId) -> bool {
        let is_linked_kind = |id| {
            self.track(id)
                .is_some_and(|t| t.kind() == TrackKind::Linked)
        };
        if first == second || !is_linked_kind(first) || !is_linked_kind(second) {
            return false;
        }
        // why: a portal already paired must drop that partner before it can pair with the new one.
        if let Some(partner) = self.linked_partner(second) {
            self.disconnect_linked_tracks(second, partner);
        }
        if let Some(partner) = self.linked_partner(first) {
            self.disconnect_linked_tracks(first, partner);
        }
        self.edit_slot(first, |slot| slot.partner = Some(second));
        self.edit_slot(second, |slot| slot.partner = Some(first));
        self.after_track_topology_change();
        true
    }

    pub(super) fn disconnect_linked_tracks(&mut self, a: TrackId, b: TrackId) {
        self.edit_slot(a, |slot| slot.partner = None);
        self.edit_slot(b, |slot| slot.partner = None);
        self.after_track_topology_change();
    }

    /// Runs `edit` and prunes preferred directions once at the end.
    ///
    /// why: a load must finish its neighbours before pairs are judged.
    pub fn deferring_revalidation<R>(&mut self, edit: impl FnOnce(&mut Self) -> R) -> R {
        self.revalidate_depth += 1;
        let result = edit(self);
        self.revalidate_depth -= 1;
        self.after_track_topology_change();
        result
    }

    pub(super) fn after_track_topology_change(&mut self) {
        if self.revalidate_depth == 0 {
            revalidate_preferred_directions(self);
        }
    }
}
