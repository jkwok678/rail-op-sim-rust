use rail_core::{
    enums::{BufferType, CrossoverType, FlyoverType, StraightType, SwitchType},
    track::Subtype,
};

use super::*;
use crate::marks::tests::{add, empty_map};

const RED: u32 = 0xff0000;
const GREEN: u32 = 0x00ff00;
const VIOLET: u32 = 0x7f00ff;

#[test]
fn runs_from_red_to_violet() {
    for (kind, low, high) in [
        (HeatmapKind::Speed, 10.0, 400.0),
        (HeatmapKind::Length, 10.0, 3000.0),
    ] {
        assert_eq!(heatmap_colour(kind, low, false), RED);
        assert_eq!(heatmap_colour(kind, high, false), VIOLET);
        assert_eq!(heatmap_colour(kind, low, true), VIOLET);
        assert_eq!(heatmap_colour(kind, high, true), RED);
    }
}

#[test]
fn puts_the_middle_at_the_geometric_mean() {
    for (kind, low, high) in [
        (HeatmapKind::Speed, 10.0_f64, 400.0),
        (HeatmapKind::Length, 10.0, 3000.0),
    ] {
        let middle = heatmap_colour(kind, (low * high).sqrt(), false);
        // why: the mean is not exact in floating point, so it may fall a step to either side of green.
        assert!((middle >> 8) & 0xff >= 0xfe);
        assert!((middle >> 16) & 0xff <= 1);
        assert!(middle & 0xff <= 1);
    }
}

#[test]
fn gives_values_outside_the_scale_the_end_colour() {
    for low in [-1.0, 0.0, 1.0] {
        assert_eq!(heatmap_colour(HeatmapKind::Speed, low, false), RED);
    }
    assert_eq!(heatmap_colour(HeatmapKind::Speed, 1000.0, false), VIOLET);
    assert_eq!(heatmap_colour(HeatmapKind::Length, 90_000.0, false), VIOLET);
}

#[test]
fn mixes_neighbouring_colours_dropping_fractions() {
    assert_eq!(
        heatmap_colour(HeatmapKind::Length, 100.0, false),
        (147 << 16) | GREEN
    );
}

#[test]
fn the_key_marks_the_seven_colours_with_their_values() {
    let values = |kind| {
        heatmap_key(kind, false)
            .iter()
            .map(|s| s.value)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        values(HeatmapKind::Speed),
        [10.0, 18.0, 34.0, 63.0, 117.0, 216.0, 400.0]
    );
    assert_eq!(
        values(HeatmapKind::Length),
        [10.0, 26.0, 67.0, 173.0, 448.0, 1159.0, 3000.0]
    );
}

#[test]
fn the_key_matches_the_colours_drawn() {
    for red_high in [false, true] {
        let key = heatmap_key(HeatmapKind::Speed, red_high);
        for stop in &key {
            let drawn = heatmap_colour(HeatmapKind::Speed, stop.value, red_high);
            assert_eq!(stop.colour, drawn);
        }
        let (first, last) = (key.first().unwrap(), key.last().unwrap());
        assert_eq!([first.position, last.position], [0.0, 1.0]);
        assert_eq!(first.colour, if red_high { VIOLET } else { RED });
    }
}

fn one(subtype: Subtype, edit: impl FnOnce(&mut RailMap, rail_core::map::TrackId)) -> RailMap {
    let mut map = empty_map();
    add(&mut map, subtype, 0, 0);
    let id = map.track_id_at(0, 0).unwrap();
    edit(&mut map, id);
    map
}

fn colours(rails: &[HeatRail]) -> Vec<u32> {
    rails.iter().map(|r| r.colour).collect()
}

fn speed(value: f64) -> u32 {
    heatmap_colour(HeatmapKind::Speed, value, false)
}

fn two_speeds(map: &mut RailMap, id: rail_core::map::TrackId) {
    map.set_main_speed(id, 40.0);
    map.set_secondary_speed(id, 160.0);
}

#[test]
fn each_rail_of_a_crossover_has_its_own_colour() {
    let map = one(Subtype::Crossover(CrossoverType::Crossover1), two_speeds);
    let rails = heat_rails(&map, HeatmapKind::Speed, false);
    assert_eq!(colours(&rails), [speed(160.0), speed(40.0)]);
}

#[test]
fn draws_lengths_with_the_ends_swapped() {
    let map = one(Subtype::Switch(SwitchType::Switch1), |map, id| {
        map.set_secondary_length(id, 700.0);
    });
    let rails = heat_rails(&map, HeatmapKind::Length, true);
    let length = |value| heatmap_colour(HeatmapKind::Length, value, true);
    assert_eq!(colours(&rails), [length(700.0), length(100.0)]);
}

#[test]
fn the_rail_on_top_of_a_flyover_is_last_main_or_not() {
    let map = one(Subtype::Flyover(FlyoverType::Flyover2), two_speeds);
    let rails = heat_rails(&map, HeatmapKind::Speed, false);
    assert_eq!(colours(&rails), [speed(40.0), speed(160.0)]);
}

#[test]
fn a_buffer_has_one_line_across_the_cell() {
    let map = one(Subtype::Buffer(BufferType::BufferLeft), |_, _| {});
    let rails = heat_rails(&map, HeatmapKind::Speed, false);
    let ends: Vec<_> = rails.iter().map(|r| (r.entry, r.exit)).collect();
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].0 + ends[0].1, 8);
}

#[test]
fn a_straight_has_one_rail_and_an_empty_map_none() {
    let map = one(Subtype::Straight(StraightType::StraightH), |_, _| {});
    let rails = heat_rails(&map, HeatmapKind::Speed, false);
    assert_eq!(colours(&rails), [speed(200.0)]);
    assert!(heat_rails(&empty_map(), HeatmapKind::Speed, false).is_empty());
}
