use super::*;
use crate::enums::{BridgeUnderpassType, CurvedType, StraightType};
use crate::track::Subtype;

fn counts(map: &RailMap) -> Vec<(String, usize)> {
    count_platforms(map).into_iter().collect()
}

fn expected(counts: &[(&str, usize)]) -> Vec<(String, usize)> {
    counts.iter().map(|&(n, c)| (n.to_owned(), c)).collect()
}

#[test]
fn counts_a_long_platform_as_one_and_an_unnamed_piece_as_a_break() {
    let mut map = line("X-PPPP-PX", &[]);
    name_cells(&mut map, &[2, 3, 4, 5, 7], "Alpha", 0);
    assert_eq!(counts(&map), expected(&[("Alpha", 2)]));
}

#[test]
fn keeps_joined_platforms_with_different_names_apart() {
    let map = line("XPPX", &[(1, "Alpha"), (2, "Beta")]);
    assert_eq!(counts(&map), expected(&[("Alpha", 1), ("Beta", 1)]));
}

#[test]
fn counts_tracks_that_lie_side_by_side_as_two() {
    let mut map = new_map();
    for gy in [0, 1] {
        for gx in [0, 1] {
            let straight = Subtype::Straight(StraightType::StraightH);
            place(&mut map, gx, gy, straight, true);
        }
        name_cells(&mut map, &[0, 1], "Alpha", gy);
    }
    assert_eq!(counts(&map), expected(&[("Alpha", 2)]));
}

#[test]
fn does_not_follow_a_diagonal() {
    let mut map = new_map();
    let font = Font::new("serif", 12.0);
    let name = map.add_text(Text::new(0.0, 0.0, "Alpha", font));
    // why: these two are joined only from the top right of the first to the bottom left of the second.
    for (at, curve) in (0..).zip([CurvedType::Curve4, CurvedType::Curve1]) {
        place(&mut map, at, at, Subtype::Curved(curve), false);
        let location = map.add_named_location(at * CELL, at * CELL).unwrap();
        assert!(map.set_name(NamedRef::NamedLocation(location), Some(name)));
    }
    assert_eq!(counts(&map), expected(&[("Alpha", 2)]));
}

#[test]
fn counts_an_exit_with_a_name_as_one() {
    let mut map = line("X-P-X", &[(2, "Alpha")]);
    name_cells(&mut map, &[0], "Alpha", 0);
    name_cells(&mut map, &[4], "East", 0);
    let mut found = counts(&map);
    found.sort();
    assert_eq!(found, expected(&[("Alpha", 2), ("East", 1)]));
}

#[test]
fn does_not_count_a_bridge_named_after_its_station() {
    let mut map = line("X-P--X", &[(2, "Alpha")]);
    let underpass = Subtype::BridgeUnderpass(BridgeUnderpassType::Underpass1);
    place(&mut map, 4, 1, underpass, false);
    name_cells(&mut map, &[4], "Alpha", 1);
    assert_eq!(counts(&map), expected(&[("Alpha", 1)]));
}

#[test]
fn leaves_out_a_railway_with_no_names() {
    assert!(counts(&line("X-P-X", &[])).is_empty());
}
