use super::*;

/// The web app's cases, whose unit is a thirty-second of a cell.
const UNIT: f64 = 32.0;

#[test]
fn puts_a_value_on_the_nearest_step() {
    for (step, expected) in [
        (None, 21.3),
        (Some(1), 22.0),
        (Some(2), 20.0),
        (Some(4), 24.0),
        (Some(8), 16.0),
        (Some(16), 32.0),
    ] {
        assert_eq!(snap_to_step(21.3 / UNIT, step, 0.0), expected / UNIT);
    }
}

#[test]
fn counts_from_the_origin_on_both_sides_of_it() {
    assert_eq!(snap_to_step(-3.0 / UNIT, Some(16), -0.5), -0.5);
    assert_eq!(snap_to_step(-40.0 / UNIT, Some(16), -0.5), -1.5);
}
