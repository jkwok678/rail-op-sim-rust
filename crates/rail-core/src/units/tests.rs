use super::*;

#[test]
fn rounds_to_one_decimal_place() {
    for (input, expected) in [(1.2345, 1.2), (2.78, 2.8), (5.0, 5.0), (0.05, 0.1)] {
        assert_eq!(round1(input), expected);
    }
}

#[test]
fn converts_kmh_to_mph() {
    assert_eq!(kmh_to_mph(100.0), 62.1);
    assert_eq!(kmh_to_mph(200.0), 124.3);
    assert_eq!(kmh_to_mph(0.0), 0.0);
}

#[test]
fn converts_metres_to_chains_and_yards() {
    let result = metres_to_imperial(100.0);
    assert_eq!((result.miles, result.chains), (0.0, 4.0));
    assert!((result.yards - 21.4).abs() < 0.05);
}

#[test]
fn converts_one_mile() {
    let result = metres_to_imperial(1609.344);
    assert_eq!((result.miles, result.chains), (1.0, 0.0));
    assert!(result.yards.abs() < 0.05);
}

#[test]
fn converts_zero() {
    assert_eq!(
        metres_to_imperial(0.0),
        Imperial {
            miles: 0.0,
            chains: 0.0,
            yards: 0.0
        }
    );
}

#[test]
fn formats_short_lengths_without_miles() {
    let result = format_imperial_length(100.0);
    assert!(result.contains("ch") && result.contains("yd"));
    assert!(!result.contains("mi"));
}

#[test]
fn formats_long_lengths_with_all_units() {
    let result = format_imperial_length(2000.0);
    assert!(result.contains("mi") && result.contains("ch") && result.contains("yd"));
}

#[test]
fn always_includes_yards() {
    assert_eq!(format_imperial_length(0.0), "0 yd");
}
