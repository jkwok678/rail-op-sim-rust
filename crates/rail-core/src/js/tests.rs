use proptest::prelude::*;

use super::{max, min, number_to_string, round, trim};

/// Written by Node 22: the bits of x, the bits of `Math.round(x)` and `String(x)`.
const FROM_NODE: &str = include_str!("node-numbers.txt");

fn number(bits: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(bits, 16).unwrap())
}

fn same(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}

#[test]
fn agrees_with_node() {
    let mut count = 0;
    for line in FROM_NODE.lines() {
        let mut parts = line.split(' ');
        let x = number(parts.next().unwrap());
        let rounded = number(parts.next().unwrap());
        let text = parts.next().unwrap();
        assert!(same(round(x), rounded), "round({x:e}) gave {:e}", round(x));
        assert_eq!(number_to_string(x), text);
        count += 1;
    }
    assert!(count > 4000, "{count}");
}

#[test]
fn rounds_the_edges_as_javascript_does() {
    assert_eq!(round(0.499_999_999_999_999_94), 0.0);
    assert_eq!(round(2.5), 3.0);
    assert_eq!(round(-2.5), -2.0);
    assert_eq!(round(4_503_599_627_370_497.0), 4_503_599_627_370_497.0);
    assert!(same(round(-0.2), -0.0));
    assert!(same(round(-0.5), -0.0));
    assert!(same(round(0.2), 0.0));
}

#[test]
fn prints_the_edges_as_javascript_does() {
    for (n, text) in [
        (16.0, "16"),
        (-0.0, "0"),
        (1e21, "1e+21"),
        (1e20, "100000000000000000000"),
        (1e-7, "1e-7"),
        (1e-6, "0.000001"),
        (f64::NAN, "NaN"),
        (f64::NEG_INFINITY, "-Infinity"),
    ] {
        assert_eq!(number_to_string(n), text);
    }
}

proptest! {
    #[test]
    fn round_gives_the_nearest_whole_number(x in -1e15_f64..1e15) {
        let r = round(x);
        prop_assert_eq!(r, r.trunc());
        // why: exact, as both are within a factor of two or one is zero.
        let difference = r - x;
        prop_assert!(difference > -0.5 && difference <= 0.5);
    }

    #[test]
    fn printed_numbers_read_back(bits in any::<u64>()) {
        let n = f64::from_bits(bits);
        prop_assume!(n.is_finite() && n != 0.0);
        prop_assert_eq!(number_to_string(n).parse::<f64>().map(f64::to_bits), Ok(n.to_bits()));
    }
}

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
fn trims_what_javascript_does() {
    assert_eq!(trim("\u{feff} \t1A01\u{a0}\n"), "1A01");
    assert_eq!(trim("\u{85}1A01\u{85}"), "\u{85}1A01\u{85}");
}
