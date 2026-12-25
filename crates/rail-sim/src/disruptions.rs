//! How often things go wrong, and what a failure is called.

use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum DisruptionLevel {
    #[default]
    None,
    Minor,
    Moderate,
    Major,
}

impl DisruptionLevel {
    pub const ALL: [Self; 4] = [Self::None, Self::Minor, Self::Moderate, Self::Major];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureKind {
    Points,
    Signal,
    Track,
}

/// why: a name and not a time, so the page can only say what the player may know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RepairBand {
    Unknown,
    UnderTenMinutes,
    UnderHalfHour,
    UnderHour,
    UnderTwoHours,
    OverTwoHours,
}
