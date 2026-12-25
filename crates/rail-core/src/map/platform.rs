//! Platforms and level crossings, with the rules for where each may go.

use super::ids::{NamedRef, TrackId};
use super::rail_map::RailMap;
use super::text_linking::Naming;
use crate::enums::Platform;
use crate::track::TrackKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    First,
    Second,
}

fn blocks_platform_when_named(kind: TrackKind) -> bool {
    matches!(
        kind,
        TrackKind::Straight | TrackKind::Directed | TrackKind::Buffer | TrackKind::Signal
    )
}

impl RailMap {
    fn platform_slot(&self, id: TrackId, side: Platform) -> Option<Slot> {
        let track = self.track(id)?;
        if track.has_level_crossing()
            || (blocks_platform_when_named(track.kind()) && self.riding_location(id).is_some())
        {
            return None;
        }
        let slots = track.subtype().platform_slots()?;
        if slots.platform1 == Some(side) {
            Some(Slot::First)
        } else {
            (slots.platform2 == Some(side)).then_some(Slot::Second)
        }
    }

    /// why: false for a side that already has its platform, unlike `add_platform`, which then looks for a name again.
    pub fn can_add_platform(&self, side: Platform, x: i32, y: i32) -> bool {
        let Some(id) = self.track_id_at(x, y) else {
            return false;
        };
        let (Some(slot), Some(track)) = (self.platform_slot(id, side), self.track(id)) else {
            return false;
        };
        match slot {
            Slot::First => !track.platform1(),
            Slot::Second => !track.platform2(),
        }
    }

    pub fn add_platform(&mut self, side: Platform, x: i32, y: i32) -> Naming {
        let Some(id) = self.track_id_at(x, y) else {
            return Naming::Unchanged;
        };
        let Some(slot) = self.platform_slot(id, side) else {
            return Naming::Unchanged;
        };
        let already_named =
            self.track(id).is_some_and(|t| t.has_platform()) && self.is_named(NamedRef::Track(id));

        match slot {
            Slot::First => self.set_platform1(id, true),
            Slot::Second => self.set_platform2(id, true),
        }

        // why: a second face on a named platform must not take the name of the station beside it.
        if already_named {
            Naming::Unchanged
        } else {
            self.link_new_element_to_text(x, y)
        }
    }

    pub fn add_level_crossing(&mut self, x: i32, y: i32) {
        let Some(id) = self.track_id_at(x, y) else {
            return;
        };
        let free = self.track(id).is_some_and(|t| {
            t.kind() == TrackKind::Straight && !t.has_platform() && !t.has_level_crossing()
        });
        if free && self.riding_location(id).is_none() {
            self.set_level_crossing(id, true);
        }
    }

    pub fn remove_platform(&mut self, x: i32, y: i32) -> bool {
        let Some(id) = self.track_id_at(x, y) else {
            return false;
        };
        let Some(track) = self.track(id).filter(|t| t.has_platform()) else {
            return false;
        };
        // why: bridge and underpass names are not platform-gated, so clearing platforms leaves their label.
        let bridge = track.kind() == TrackKind::BridgeUnderpass;
        self.set_platform1(id, false);
        self.set_platform2(id, false);
        if !bridge && let Some(label) = self.name_of(NamedRef::Track(id)) {
            self.set_name(NamedRef::Track(id), None);
            self.delete_text_if_unused(label);
        }
        true
    }

    pub fn remove_level_crossing(&mut self, x: i32, y: i32) -> bool {
        let Some(id) = self
            .track_id_at(x, y)
            .filter(|&id| self.track(id).is_some_and(|t| t.has_level_crossing()))
        else {
            return false;
        };
        self.set_level_crossing(id, false);
        true
    }
}
