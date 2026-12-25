use std::path::PathBuf;

use super::super::{convert_railos_railway, convert_railos_timetable, decode_railos_text};
use crate::map::SerializedMap;
use crate::timetable::{Timetable, has_errors, validate_timetable};

fn test_data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-data")
        .join(name)
}

#[test]
fn lea_valley_rly_matches_reference_yaml() {
    let bytes = std::fs::read(test_data("Lea Valley.rly")).unwrap();
    let result = convert_railos_railway(&decode_railos_text(&bytes), &[]).unwrap();
    let expected_yaml = std::fs::read_to_string(test_data("Lea Valley.railway.yaml")).unwrap();
    let expected = SerializedMap::parse(&expected_yaml).unwrap();
    let actual = result.map.to_serialized();
    assert_eq!(
        serde_json::to_value(&actual).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
}

#[test]
fn lea_valley_ttb_matches_reference_yaml() {
    let bytes = std::fs::read(test_data("Lea Valley Lines 2022.ttb")).unwrap();
    let result =
        convert_railos_timetable(&decode_railos_text(&bytes), Some("Lea Valley Lines 2022"))
            .unwrap();
    let expected_yaml =
        std::fs::read_to_string(test_data("Lea Valley Lines 2022.timetable.yaml")).unwrap();
    let expected = Timetable::from_yaml(&expected_yaml).unwrap();
    assert_eq!(
        serde_json::to_value(&result.timetable).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );

    let rly_bytes = std::fs::read(test_data("Lea Valley.rly")).unwrap();
    let rly = convert_railos_railway(&decode_railos_text(&rly_bytes), &[]).unwrap();
    let issues = validate_timetable(&result.timetable, Some(&rly.map));
    assert!(!has_errors(&issues), "issues: {issues:?}");
}
