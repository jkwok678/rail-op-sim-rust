use std::time::{Duration, Instant};

use indexmap::IndexSet;
use proptest::prelude::*;

use super::super::pieces::{Piece, piece_of};
use super::super::{
    RailosRailwayResult, RailosTimetableResult, convert_railos_railway, convert_railos_timetable,
    railos_cell,
};
use super::arbitraries::{
    arb_latin1_junk, arb_live_ttb_entry, arb_rly, arb_rly_parts, arb_ttb, arb_ttb_mutated,
    mutate_lines,
};
use super::builders::{RlyParts, build_rly};
use crate::map::{ElementRef, RailMap, SerializedMap};
use crate::timetable::{parse_timetable, validate_timetable};

const CONVERT_BUDGET: Duration = Duration::from_millis(250);

/// why: C1 and C5 in one place: a conversion returns or returns InvalidRailosFileError inside the budget.
fn convert_or_refuse<T, E>(convert: impl FnOnce() -> Result<T, E>) -> Option<T> {
    let started = Instant::now();
    let result = convert().ok();
    assert!(
        started.elapsed() < CONVERT_BUDGET,
        "conversion exceeded budget: {:?}",
        started.elapsed()
    );
    result
}

/// why: C2, the converted railway is what the editor's own loader accepts, and it survives a save and reload.
fn expect_loadable_railway(result: &RailosRailwayResult) {
    let saved = result.map.to_serialized();
    let yaml = serde_json::to_string(&saved).unwrap();
    let parsed = SerializedMap::parse(&yaml).unwrap();
    let reloaded = RailMap::from_serialized(&parsed).unwrap();
    assert_eq!(
        serde_json::to_string(&reloaded.to_serialized()).unwrap(),
        yaml
    );
}

/// why: C3, the converted timetable passes the same gate as an opened file; validation issues are allowed, a panic is not.
fn expect_loadable_timetable(result: &RailosTimetableResult) {
    let value = serde_json::to_value(&result.timetable).unwrap();
    let parsed = parse_timetable(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
    let _ = validate_timetable(&parsed, None);
    let refs: IndexSet<&str> = result
        .timetable
        .services
        .iter()
        .map(|s| s.reference.as_str())
        .collect();
    assert_eq!(refs.len(), result.timetable.services.len());
}

fn mentions(warnings: &[String], h: i64, v: i64) -> bool {
    let prefix = format!("RailOS ({h}, {v})");
    warnings.iter().any(|w| w.starts_with(&prefix))
}

/// why: no silent drops, every element of the file is either in the map or named by a warning.
fn expect_every_element_accounted(parts: &RlyParts, result: &RailosRailwayResult) {
    for el in &parts.active {
        let Ok(h) = i32::try_from(el.h) else {
            continue;
        };
        let Ok(v) = i32::try_from(el.v) else {
            continue;
        };
        if v == i32::MIN {
            continue;
        }
        let cell = railos_cell(h, v);
        if result.map.track_at(cell.gx, cell.gy).is_some() || mentions(&result.warnings, el.h, el.v)
        {
            continue;
        }
        panic!("active piece {} at ({}, {}) vanished", el.tag, el.h, el.v);
    }
    for el in &parts.inactive {
        let Ok(h) = i32::try_from(el.h) else {
            continue;
        };
        let Ok(v) = i32::try_from(el.v) else {
            continue;
        };
        if v == i32::MIN {
            continue;
        }
        let cell = railos_cell(h, v);
        let track = result.map.track_at(cell.gx, cell.gy);
        let at = result.map.element_at(cell.gx, cell.gy);
        let piece = piece_of(el.tag);
        let present = (piece == Piece::Platform && track.is_some_and(|t| t.has_platform()))
            || (piece == Piece::Concourse && matches!(at, Some(ElementRef::Concourse(_))))
            || (piece == Piece::Parapet && matches!(at, Some(ElementRef::Parapet(_))))
            || (piece == Piece::Named && result.map.named_location_at(cell.gx, cell.gy).is_some())
            || (piece == Piece::LevelCrossing && track.is_some_and(|t| t.has_level_crossing()));
        if present || mentions(&result.warnings, el.h, el.v) {
            continue;
        }
        panic!("inactive piece {} at ({}, {}) vanished", el.tag, el.h, el.v);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn fuzz_well_formed_rly_converts_or_refuses_cleanly(parts in arb_rly_parts()) {
        if let Some(result) = convert_or_refuse(|| convert_railos_railway(&build_rly(&parts), &[])) {
            expect_loadable_railway(&result);
            expect_every_element_accounted(&parts, &result);
        }
    }

    #[test]
    fn fuzz_damaged_rly_converts_or_refuses_cleanly(text in mutate_lines(arb_rly())) {
        if let Some(result) = convert_or_refuse(|| convert_railos_railway(&text, &[])) {
            expect_loadable_railway(&result);
        }
    }

    #[test]
    fn fuzz_random_latin1_rly_refused_cleanly(text in arb_latin1_junk()) {
        let _ = convert_or_refuse(|| convert_railos_railway(&text, &[]));
    }

    #[test]
    fn fuzz_ttb_converts_or_refuses_cleanly(text in prop_oneof![arb_ttb(), arb_ttb_mutated(), arb_latin1_junk()]) {
        if let Some(result) = convert_or_refuse(|| convert_railos_timetable(&text, None)) {
            expect_loadable_timetable(&result);
        }
    }

    #[test]
    fn fuzz_ttb_one_broken_entry_preserves_other_services(
        list in prop::collection::vec(arb_live_ttb_entry(), 1..=6).prop_map(|list| {
            list.into_iter()
                .enumerate()
                .map(|(i, e)| {
                    let tail = e.find(';').map_or("", |pos| &e[pos..]);
                    format!("R{i}{tail}")
                })
                .collect::<Vec<_>>()
        }),
        pick in any::<usize>(),
    ) {
        let i = pick % list.len();
        let make_file = |es: &[String]| {
            let mut parts = vec!["RailOS timetable".to_owned(), "06:00".to_owned()];
            parts.extend_from_slice(es);
            parts.push(String::new());
            parts.join("\0")
        };
        let before = convert_railos_timetable(&make_file(&list), None).unwrap();
        let mut broken = list;
        broken[i] = format!("R{i};Broken,nonsense");
        let after = convert_railos_timetable(&make_file(&broken), None).unwrap();
        let target_ref = format!("R{i}");
        let expected: Vec<_> = before
            .timetable
            .services
            .into_iter()
            .filter(|s| s.reference != target_ref)
            .collect();
        assert_eq!(after.timetable.services, expected);
        let needle = format!("\"R{i};Broken");
        assert!(
            after.warnings.iter().any(|w| w.contains(&needle)),
            "warnings: {:?}",
            after.warnings
        );
    }
}
