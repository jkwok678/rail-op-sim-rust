//! A piece of track on the map: its data, speeds, lengths and preferred directions.

use serde::{Deserialize, Serialize};

use super::color::{
    DEFAULT_MAIN_LENGTH, DEFAULT_MAIN_SPEED, DEFAULT_SECONDARY_LENGTH, DEFAULT_SECONDARY_SPEED,
};
use super::data::TrackData;
use super::kind::{Subtype, TrackKind};
use super::links::{LINK_CENTRE, is_traversable_link_pair, opposite_link};
use super::signal_aspects::SignalAspect;

/// why: link indices 0–8, one entry→exit pair per travel direction, matching railway-dot-exe ELink/XLink so switch routes stay distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PreferredDirection {
    pub entry: u8,
    pub exit: u8,
}

/// why: "mixed" only happens on multi-route cells, where each route is mirrored or not on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackDirectionality {
    None,
    OneWay,
    Bidirectional,
    Mixed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    data: TrackData,
    pub x: i32,
    pub y: i32,
    pub main_speed: f64,
    pub main_length: f64,
    /// why: -1 for a kind with no secondary path.
    secondary_speed: f64,
    secondary_length: f64,
    /// why: bit i set means link i is active.
    link_mask: u16,
    /// why: placement-time identity, like speed, so `restore_defaults` does not clear it.
    preferred_directions: Vec<PreferredDirection>,
}

impl Track {
    pub fn new(data: TrackData, x: i32, y: i32) -> Self {
        let (secondary_speed, secondary_length) = if data.kind().has_secondary_path() {
            (DEFAULT_SECONDARY_SPEED, DEFAULT_SECONDARY_LENGTH)
        } else {
            (-1.0, -1.0)
        };
        Self {
            data,
            x,
            y,
            main_speed: DEFAULT_MAIN_SPEED,
            main_length: DEFAULT_MAIN_LENGTH,
            secondary_speed,
            secondary_length,
            link_mask: data
                .subtype()
                .links()
                .iter()
                .fold(0, |mask, &link| mask | (1 << link)),
            preferred_directions: Vec::new(),
        }
    }

    pub fn data(&self) -> &TrackData {
        &self.data
    }

    pub fn kind(&self) -> TrackKind {
        self.data.kind()
    }

    pub fn subtype(&self) -> Subtype {
        self.data.subtype()
    }

    pub fn secondary_speed(&self) -> f64 {
        self.secondary_speed
    }

    pub fn secondary_length(&self) -> f64 {
        self.secondary_length
    }

    /// Does nothing on a kind with no secondary path.
    pub fn set_secondary_speed(&mut self, speed: f64) {
        if self.kind().has_secondary_path() {
            self.secondary_speed = speed;
        }
    }

    /// Does nothing on a kind with no secondary path.
    pub fn set_secondary_length(&mut self, length: f64) {
        if self.kind().has_secondary_path() {
            self.secondary_length = length;
        }
    }

    pub fn restore_defaults(&mut self) {
        self.main_speed = DEFAULT_MAIN_SPEED;
        self.main_length = DEFAULT_MAIN_LENGTH;
        self.set_secondary_speed(DEFAULT_SECONDARY_SPEED);
        self.set_secondary_length(DEFAULT_SECONDARY_LENGTH);
    }

    pub fn has_link(&self, link: u8) -> bool {
        link < 9 && self.link_mask & (1 << link) != 0
    }

    pub fn preferred_directions(&self) -> &[PreferredDirection] {
        &self.preferred_directions
    }

    /// why: a preferred direction may point into the edge opposite a buffer or exit's only link, matching railway-dot-exe; a linked track's mouth is a hop, not a place a route may end.
    pub fn is_terminus_dead_end(&self, link: u8) -> bool {
        if link == LINK_CENTRE {
            return false;
        }
        match self.data.subtype().links() {
            &[only] => link == opposite_link(only),
            _ => false,
        }
    }

    /// why: an impossible turn, a direction against a one-way track, or a repeat of the same pair is rejected so the recorded routes stay runnable.
    pub fn add_preferred_direction(&mut self, entry: u8, exit: u8) -> bool {
        let usable = |link| self.has_link(link) || self.is_terminus_dead_end(link);
        let pair = PreferredDirection { entry, exit };
        if !usable(entry)
            || !usable(exit)
            || !is_traversable_link_pair(self.subtype(), entry, exit, true)
            || self.preferred_directions.contains(&pair)
        {
            return false;
        }
        self.preferred_directions.push(pair);
        true
    }

    /// why: only the exact pair is removed, so undoing one direction of a two-way route leaves the other running.
    pub fn remove_preferred_direction(&mut self, entry: u8, exit: u8) -> bool {
        let pair = PreferredDirection { entry, exit };
        let Some(i) = self.preferred_directions.iter().position(|&p| p == pair) else {
            return false;
        };
        self.preferred_directions.remove(i);
        true
    }

    pub fn clear_preferred_directions(&mut self) {
        self.preferred_directions.clear();
    }

    pub fn has_preferred_direction(&self) -> bool {
        !self.preferred_directions.is_empty()
    }

    /// why: each route on a switch, crossover or flyover is judged on its own, so one cell can hold both mirrored and one-way pairs.
    pub fn is_direction_mirrored(&self, p: PreferredDirection) -> bool {
        self.preferred_directions.contains(&PreferredDirection {
            entry: p.exit,
            exit: p.entry,
        })
    }

    pub fn directionality(&self) -> TrackDirectionality {
        let total = self.preferred_directions.len();
        if total == 0 {
            return TrackDirectionality::None;
        }
        let mirrored = self
            .preferred_directions
            .iter()
            .filter(|&&p| self.is_direction_mirrored(p))
            .count();
        if mirrored == 0 {
            TrackDirectionality::OneWay
        } else if mirrored == total {
            TrackDirectionality::Bidirectional
        } else {
            TrackDirectionality::Mixed
        }
    }

    pub fn is_bidirectional(&self) -> bool {
        self.directionality() == TrackDirectionality::Bidirectional
    }

    pub fn has_platform(&self) -> bool {
        self.platform1() || self.platform2()
    }

    pub fn platform1(&self) -> bool {
        self.data.platforms().is_some_and(|(first, _)| first)
    }

    pub fn platform2(&self) -> bool {
        self.data.platforms().is_some_and(|(_, second)| second)
    }

    /// Does nothing on a kind that cannot have platforms.
    pub fn set_platform1(&mut self, on: bool) {
        if let Some((platform1, _)) = self.data.platforms_mut() {
            *platform1 = on;
        }
    }

    /// Does nothing on a kind that cannot have platforms.
    pub fn set_platform2(&mut self, on: bool) {
        if let Some((_, platform2)) = self.data.platforms_mut() {
            *platform2 = on;
        }
    }

    pub fn has_level_crossing(&self) -> bool {
        matches!(
            self.data,
            TrackData::Straight {
                level_crossing: true,
                ..
            }
        )
    }

    pub fn add_level_crossing(&mut self) {
        self.set_level_crossing(true);
    }

    pub fn remove_level_crossing(&mut self) {
        self.set_level_crossing(false);
    }

    fn set_level_crossing(&mut self, on: bool) {
        if let TrackData::Straight { level_crossing, .. } = &mut self.data {
            *level_crossing = on;
        }
    }

    /// `None` for anything but a signal.
    pub fn aspect(&self) -> Option<i32> {
        match self.data {
            TrackData::Signal { aspect, .. } => Some(aspect),
            _ => None,
        }
    }

    pub fn set_aspect(&mut self, value: SignalAspect) {
        if let TrackData::Signal { aspect, .. } = &mut self.data {
            *aspect = value.value();
        }
    }
}
