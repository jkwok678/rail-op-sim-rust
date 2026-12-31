use super::{max, min, to_text};

#[test]
fn the_larger_zero_is_the_positive_one_and_the_smaller_the_negative() {
    for (a, b) in [(0.0, -0.0), (-0.0, 0.0)] {
        assert!(max(a, b).is_sign_positive());
        assert!(min(a, b).is_sign_negative());
    }
    assert_eq!((max(1.0, 2.0), max(2.0, 1.0)), (2.0, 2.0));
    assert_eq!((min(1.0, 2.0), min(2.0, 1.0)), (1.0, 1.0));
}

#[test]
fn text_has_no_needless_decimals_or_sign() {
    for (n, text) in [(16.0, "16"), (-2.5, "-2.5"), (0.0, "0"), (-0.0, "0")] {
        assert_eq!(to_text(n), text);
    }
}
