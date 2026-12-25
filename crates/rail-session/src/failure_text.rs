//! What the tooltip over a failure says.

use rail_sim::disruptions::{FailureKind, RepairBand};

pub fn failure_text(kind: FailureKind, repair: RepairBand) -> String {
    let what = match kind {
        FailureKind::Points => "Points failed. Repair time",
        FailureKind::Signal => "Signal failed. Repair time",
        FailureKind::Track => "Temporary Speed Restriction in place. Restoration time",
    };
    let how_long = match repair {
        RepairBand::Unknown => "not yet known.",
        RepairBand::UnderTenMinutes => "only a few minutes.",
        RepairBand::UnderHalfHour => "30 minutes or less.",
        RepairBand::UnderHour => "30 minutes to an hour.",
        RepairBand::UnderTwoHours => "1 to 2 hours.",
        RepairBand::OverTwoHours => "over 2 hours.",
    };
    format!("{what} {how_long}")
}

#[cfg(test)]
mod tests;
