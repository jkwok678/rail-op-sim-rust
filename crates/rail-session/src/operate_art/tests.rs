use std::{collections::BTreeSet, path::Path};

use rail_core::track::{Subtype, TrackKind};
use rail_sim::view_types::{PointsView, SignalView};

use super::*;
use crate::test_fixtures::sim_view;

const FOUR: i32 = 4;
const SHUNT: i32 = 1;

fn files(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

fn lit(aspect: i32, capability: i32) -> Vec<String> {
    signal_art(SignalType::SignalRight, aspect, capability, false, false)
}

#[test]
fn lights_a_four_aspect_signal_for_each_aspect() {
    assert_eq!(lit(0, FOUR), files(&["signalRight.svg"]));
    assert_eq!(lit(1, FOUR), files(&["signalRightYellow.svg"]));
    assert_eq!(lit(2, FOUR), files(&["signalRightDoubleYellow.svg"]));
    assert_eq!(lit(3, FOUR), files(&["signalRightGreen.svg"]));
}

#[test]
fn shows_no_double_yellow_on_a_three_aspect_signal_and_no_yellow_on_a_two() {
    assert_eq!(lit(2, 3), files(&["signalRightGreen.svg"]));
    assert_eq!(lit(1, 2), files(&["signalRightGreen.svg"]));
}

#[test]
fn shows_two_reds_or_two_whites_on_a_shunt_signal() {
    let shunt = |aspect| signal_art(SignalType::SignalLeftDown, aspect, SHUNT, false, false);
    assert_eq!(shunt(0), files(&["shuntLeftDownRed.svg"]));
    assert_eq!(shunt(3), files(&["shuntLeftDownWhite.svg"]));
}

#[test]
fn shows_a_failed_signal_the_same_whatever_else_it_shows() {
    for aspect in [0, 3] {
        for calling_on in [false, true] {
            let failed =
                |capability| signal_art(SignalType::SignalUp, aspect, capability, calling_on, true);
            assert_eq!(failed(FOUR), files(&["signalUpFailed.svg"]));
            assert_eq!(failed(SHUNT), files(&["shuntUpFailed.svg"]));
        }
    }
}

fn points(subtype: SwitchType, a: u8, b: u8) -> Option<Vec<String>> {
    points_art(subtype, a, b).map(Vec::from)
}

#[test]
fn draws_the_gapped_points_and_the_rail_they_lie_for() {
    assert_eq!(
        points(SwitchType::Switch3, 3, 5),
        Some(files(&["switchGapped3.svg", "switchStraight3.svg"]))
    );
    assert_eq!(
        points(SwitchType::Switch3, 8, 3),
        Some(files(&["switchGapped3.svg", "switchDiverging3.svg"]))
    );
}

#[test]
fn names_a_splits_legs_as_forks() {
    let split = |a, b| points(SwitchType::SwitchSplit1, a, b).unwrap().remove(1);
    assert_eq!(split(2, 3), "switchSplitLeftFork1.svg");
    assert_eq!(split(3, 8), "switchSplitRightFork1.svg");
}

#[test]
fn gives_a_switchs_two_rails_different_legs() {
    for &subtype in SwitchType::ALL {
        let legs: Vec<String> = Subtype::Switch(subtype)
            .rails()
            .iter()
            .map(|rail| points(subtype, rail.a, rail.b).unwrap().remove(1))
            .collect();
        assert_eq!(legs.len(), 2, "{subtype}");
        assert_ne!(legs[0], legs[1], "{subtype}");
    }
}

#[test]
fn ignores_a_rail_the_points_do_not_have() {
    assert_eq!(points(SwitchType::Switch3, 0, 8), None);
}

#[test]
fn keys_each_signal_and_set_of_points_by_cell() {
    let signal = |gx, aspect, failed| SignalView {
        gx,
        gy: 2,
        subtype: SignalType::SignalLeft,
        aspect,
        aspects: FOUR,
        calling_on: false,
        failed,
    };
    let mut view = sim_view();
    view.signals = vec![signal(1, 3, false), signal(4, 0, true)];
    view.points = vec![PointsView {
        gx: -1,
        gy: 0,
        subtype: SwitchType::Switch3,
        a: 3,
        b: 5,
    }];
    let art = operate_art(Some(&view));
    let at = |gx, gy| art.get(&Cell { gx, gy }).cloned();
    assert_eq!(art.len(), 3);
    assert_eq!(at(1, 2), Some(files(&["signalLeftGreen.svg"])));
    assert_eq!(at(4, 2), Some(files(&["signalLeftFailed.svg"])));
    assert_eq!(
        at(-1, 0),
        Some(files(&["switchGapped3.svg", "switchStraight3.svg"]))
    );
    assert!(operate_art(None).is_empty());
}

fn tiles(subtype: StraightType, count: usize, manual: bool) -> Vec<String> {
    (0..count)
        .filter_map(|i| open_crossing_tile(subtype, i, count, manual))
        .collect()
}

#[test]
fn turns_the_barriers_along_a_single_track() {
    assert_eq!(
        tiles(StraightType::StraightH, 1, false),
        files(&["levelCrossingV.svg"])
    );
    assert_eq!(
        tiles(StraightType::StraightV, 1, false),
        files(&["levelCrossingH.svg"])
    );
}

#[test]
fn puts_barriers_on_the_outer_sides_of_a_crossing_over_several_tracks() {
    assert_eq!(
        tiles(StraightType::StraightH, 3, false),
        files(&[
            "levelCrossingVTop.svg",
            "levelCrossingPlain.svg",
            "levelCrossingVBottom.svg"
        ])
    );
    assert_eq!(
        tiles(StraightType::StraightV, 3, false),
        files(&[
            "levelCrossingHLeft.svg",
            "levelCrossingPlain.svg",
            "levelCrossingHRight.svg"
        ])
    );
}

#[test]
fn has_manual_art_for_each_tile() {
    assert_eq!(
        tiles(StraightType::StraightH, 1, true),
        files(&["levelCrossingVManual.svg"])
    );
    assert_eq!(
        tiles(StraightType::StraightV, 3, true),
        files(&[
            "levelCrossingHLeftManual.svg",
            "levelCrossingPlainManual.svg",
            "levelCrossingHRightManual.svg"
        ])
    );
    assert!(tiles(StraightType::StraightLeftUp, 1, false).is_empty());
}

fn crossing(barriers: BarrierState, manual: bool, forgotten: bool) -> SimView {
    let mut view = sim_view();
    view.level_crossings = vec![LevelCrossingView {
        subtype: StraightType::StraightV,
        cells: vec![Cell { gx: 4, gy: 5 }],
        barriers,
        manual,
        forgotten,
    }];
    view
}

/// What the one crossing shows: nothing, hidden, or a file.
fn shown(view: &SimView, flash_on: bool, zoomed_out: bool) -> Option<Option<String>> {
    crossing_art(Some(view), flash_on, zoomed_out)
        .get(&Cell { gx: 4, gy: 5 })
        .cloned()
}

fn plain() -> Option<Option<String>> {
    Some(Some("levelCrossingH.svg".to_owned()))
}

fn manual() -> Option<Option<String>> {
    Some(Some("levelCrossingHManual.svg".to_owned()))
}

#[test]
fn shows_lowered_barriers_and_keeps_the_usual_art_while_they_are_up() {
    let down = crossing(BarrierState::Down, false, false);
    assert_eq!(shown(&down, false, false), plain());
    let up = crossing(BarrierState::Up, false, false);
    assert_eq!(shown(&up, true, false), None);
    assert!(!crossings_flashing(&up));
}

#[test]
fn shows_the_manual_art_for_a_crossing_lowered_by_hand() {
    let down = crossing(BarrierState::Down, true, false);
    assert_eq!(shown(&down, false, false), manual());
    let lowering = crossing(BarrierState::Lowering, true, false);
    assert_eq!(shown(&lowering, true, false), manual());
    let raising = crossing(BarrierState::Raising, true, false);
    assert_eq!(shown(&raising, true, false), plain());
}

#[test]
fn alternates_while_the_barriers_move() {
    for moving in [BarrierState::Lowering, BarrierState::Raising] {
        let view = crossing(moving, false, false);
        assert_eq!(shown(&view, true, false), plain());
        assert_eq!(shown(&view, false, false), None);
        assert!(crossings_flashing(&view));
    }
}

#[test]
fn blinks_a_forgotten_crossing_off_but_only_zoomed_out() {
    let left = crossing(BarrierState::Down, true, true);
    assert_eq!(shown(&left, true, true), manual());
    assert_eq!(shown(&left, false, true), Some(None));
    assert_eq!(shown(&left, false, false), manual());
    assert!(crossings_flashing(&left));
    let used = crossing(BarrierState::Down, true, false);
    assert_eq!(shown(&used, false, true), manual());
}

/// Every file operate mode can ask for.
fn every_file() -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for &subtype in SignalType::ALL {
        for capability in 1..=4 {
            for aspect in 0..=3 {
                for (calling_on, failed) in [(false, false), (true, false), (false, true)] {
                    all.extend(signal_art(subtype, aspect, capability, calling_on, failed));
                }
            }
        }
    }
    for subtype in Subtype::of_kind(TrackKind::Switch) {
        let Subtype::Switch(switch) = subtype else {
            continue;
        };
        for rail in subtype.rails() {
            all.extend(points_art(switch, rail.a, rail.b).into_iter().flatten());
        }
    }
    for subtype in [StraightType::StraightH, StraightType::StraightV] {
        for count in [1, 3] {
            for manual in [false, true] {
                all.extend(tiles(subtype, count, manual));
            }
        }
    }
    all
}

#[test]
fn every_operate_art_file_is_there_and_every_state_has_one() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/graphics");
    let all = every_file();
    let missing: Vec<&String> = all.iter().filter(|f| !folder.join(f).exists()).collect();
    assert_eq!(missing, Vec::<&String>::new());
    assert_eq!(all.len(), 8 * 9 + 32 * 3 + 2 * (2 * 3 + 1));
}
