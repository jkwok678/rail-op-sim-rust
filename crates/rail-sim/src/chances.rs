//! How likely each thing is to go wrong.

use serde::{Deserialize, Serialize};

use crate::disruptions::DisruptionLevel;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ByLevel {
    pub minor: f64,
    pub moderate: f64,
    pub major: f64,
}

impl ByLevel {
    /// The chance at a level, or `None` when it is switched off.
    pub fn at(&self, level: DisruptionLevel) -> Option<f64> {
        match level {
            DisruptionLevel::None => None,
            DisruptionLevel::Minor => Some(self.minor),
            DisruptionLevel::Moderate => Some(self.moderate),
            DisruptionLevel::Major => Some(self.major),
        }
    }
}

/// why: each is "one in this many". RailOS's own are too rare for a test to meet, so an engine can be given others.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chances {
    /// why: RailOS rolls ten times a second, so an hour between failures is 1 in this many.
    pub train_failure_steps_per_hour: f64,
    /// why: rolled each time a set of points is about to move.
    pub points: ByLevel,
    /// why: rolled for each signal along a route as it is set, and as a train passes one.
    pub signal: ByLevel,
    /// why: the mean days between restrictions on one piece of plain track, as RailOS counts them.
    pub track_days: ByLevel,
}

pub const RAILOS_CHANCES: Chances = Chances {
    train_failure_steps_per_hour: 36_000.0,
    points: ByLevel {
        minor: 1000.0,
        moderate: 400.0,
        major: 200.0,
    },
    signal: ByLevel {
        minor: 2000.0,
        moderate: 1000.0,
        major: 500.0,
    },
    track_days: ByLevel {
        minor: 200.0,
        moderate: 100.0,
        major: 50.0,
    },
};
