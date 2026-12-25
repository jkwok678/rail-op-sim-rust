use super::*;

#[test]
fn says_how_long_failed_points_will_take() {
    for (repair, text) in [
        (RepairBand::Unknown, "not yet known."),
        (RepairBand::UnderTenMinutes, "only a few minutes."),
        (RepairBand::UnderHalfHour, "30 minutes or less."),
        (RepairBand::UnderHour, "30 minutes to an hour."),
        (RepairBand::UnderTwoHours, "1 to 2 hours."),
        (RepairBand::OverTwoHours, "over 2 hours."),
    ] {
        assert_eq!(
            failure_text(FailureKind::Points, repair),
            format!("Points failed. Repair time {text}")
        );
    }
}

#[test]
fn says_what_has_failed() {
    for (kind, text) in [
        (
            FailureKind::Points,
            "Points failed. Repair time over 2 hours.",
        ),
        (
            FailureKind::Signal,
            "Signal failed. Repair time over 2 hours.",
        ),
        (
            FailureKind::Track,
            "Temporary Speed Restriction in place. Restoration time over 2 hours.",
        ),
    ] {
        assert_eq!(failure_text(kind, RepairBand::OverTwoHours), text);
    }
}
