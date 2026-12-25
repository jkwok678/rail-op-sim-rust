use super::*;
use crate::test_fixtures::{seg, train_view};

const HALF: f64 = CELL_SIZE / 2.0;

fn along(gx: i32) -> ViewSeg {
    seg(gx, 0, 0.0, 1.0)
}

fn near(a: Point, b: Point) {
    assert!(dist(a, b) < 1e-9, "{a:?} is not {b:?}");
}

#[test]
fn puts_link_edges_half_a_cell_out_with_grid_up_drawn_up() {
    near(edge_point(0, 0, 5), point(HALF, 0.0));
    near(edge_point(0, 0, 1), point(0.0, -HALF));
}

#[test]
fn measures_along_a_segment_through_the_middle_of_the_cell() {
    near(point_along(&along(0), 0.0), point(-HALF, 0.0));
    near(point_along(&along(0), 0.5), point(0.0, 0.0));
    near(point_along(&along(0), 0.75), point(HALF / 2.0, 0.0));
}

#[test]
fn bends_a_span_through_the_middle_only_when_it_crosses_it() {
    assert_eq!(span_points(&along(0)).len(), 3);
    assert_eq!(span_points(&seg(0, 0, 0.6, 1.0)).len(), 2);
}

#[test]
fn joins_a_trains_spans_into_one_line_without_repeats() {
    let mut train = train_view();
    train.segs = vec![along(0), along(1)];
    let paths = train_paths(&train);
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0].len(), 5);
    near(paths[0][4], point(CELL_SIZE + HALF, 0.0));
}

#[test]
fn follows_a_tight_curve_round_the_corner() {
    let curve = ViewSeg {
        exit: 7,
        ..along(0)
    };
    let path = seg_path(&curve);
    near(path[0], edge_point(0, 0, 3));
    near(path[path.len() - 1], edge_point(0, 0, 7));
    let mid = point_along(&curve, 0.5);
    near(mid, point(-HALF / 4.0, HALF / 4.0));
    let span = span_points(&ViewSeg { from: 0.5, ..curve });
    near(span[0], mid);
}

#[test]
fn keeps_straight_and_gentle_curves_through_the_middle() {
    assert_eq!(seg_path(&along(0)).len(), 3);
    let turn = ViewSeg {
        exit: 8,
        ..along(0)
    };
    near(seg_path(&turn)[1], point(0.0, 0.0));
}

#[test]
fn breaks_the_line_at_a_hop_between_linked_tracks() {
    let paths = joined_paths(&[along(0), seg(9, 4, 0.0, 1.0)]);
    assert_eq!(paths.len(), 2);
    near(paths[0][paths[0].len() - 1], edge_point(0, 0, 5));
    near(paths[1][0], edge_point(9, 4, 3));
}

#[test]
fn shows_only_the_lamps_a_signal_has() {
    assert_eq!(signal_lamp(0, 4), Lamp::Red);
    assert_eq!(signal_lamp(2, 4), Lamp::DoubleYellow);
    assert_eq!(signal_lamp(2, 3), Lamp::Green);
    assert_eq!(signal_lamp(1, 2), Lamp::Green);
    assert_eq!(signal_lamp(3, 1), Lamp::White);
}

#[test]
fn colours_a_train_by_what_it_is_doing() {
    let color = |status, wait, failed| {
        let mut train = train_view();
        (train.status, train.wait, train.failed) = (status, wait, failed);
        train_color(&train)
    };
    use TrainStatus as S;
    assert_eq!(color(S::Running, None, false), 0xcbd5e1);
    assert_eq!(color(S::Waiting, Some(WaitReason::Signal), false), 0x66ff00);
    assert_eq!(color(S::Waiting, None, false), 0x86efac);
    assert_eq!(color(S::Crashed, None, false), 0xdc2626);
    assert_eq!(
        color(S::Waiting, Some(WaitReason::Signaller), false),
        0xfbbf24
    );
    for status in [S::Running, S::Dwelling, S::Waiting] {
        assert_eq!(color(status, None, true), 0xff6600);
    }
    assert_eq!(color(S::Crashed, None, true), 0xdc2626);
    let mut calling = train_view();
    calling.calling_on_allowed = true;
    assert_eq!(train_color(&calling), 0xff33ff);
}

#[test]
fn takes_the_tail_of_a_line() {
    let line = [point(0.0, 0.0), point(10.0, 0.0)];
    assert_eq!(path_tail(&line, 4.0), [point(6.0, 0.0), point(10.0, 0.0)]);
    assert_eq!(path_tail(&line, 25.0), line);
}

#[test]
fn keeps_the_bend_when_the_tail_spans_one() {
    let bent = [point(0.0, 0.0), point(10.0, 0.0), point(10.0, 10.0)];
    let tail = path_tail(&bent, 14.0);
    assert_eq!(tail, [point(6.0, 0.0), point(10.0, 0.0), point(10.0, 10.0)]);
}

#[test]
fn anchors_a_label_at_the_middle_of_a_straight_path() {
    let anchor = label_anchor(&[vec![point(0.0, 0.0), point(10.0, 0.0)]]).unwrap();
    near(point(anchor.x, anchor.y), point(5.0, 0.0));
    assert!(anchor.angle.abs() < 1e-9);
}

#[test]
fn never_turns_a_label_upside_down() {
    let left = label_anchor(&[vec![point(10.0, 0.0), point(0.0, 0.0)]]).unwrap();
    assert!(left.angle.abs() < 1e-9);
    for (a, b) in [(0.0, 10.0), (10.0, 0.0)] {
        let vertical = label_anchor(&[vec![point(0.0, a), point(0.0, b)]]).unwrap();
        assert!((vertical.angle - FRAC_PI_2).abs() < 1e-9);
    }
}

#[test]
fn finds_the_top_left_of_the_longest_piece() {
    let short = vec![point(-90.0, -90.0), point(-89.0, -90.0)];
    let mut long = vec![point(10.0, 5.0), point(4.0, 20.0)];
    let found = |long: &Vec<Point>| top_left(&[short.clone(), long.clone()]);
    assert_eq!(found(&long), Some(point(4.0, 5.0)));
    long.reverse();
    assert_eq!(found(&long), Some(point(4.0, 5.0)));
    assert_eq!(top_left(&[]), None);
}

#[test]
fn anchors_a_label_on_the_longest_piece() {
    let anchor = label_anchor(&[
        vec![point(0.0, 0.0), point(2.0, 0.0)],
        vec![point(0.0, 100.0), point(0.0, 108.0)],
    ])
    .unwrap();
    near(point(anchor.x, anchor.y), point(0.0, 104.0));
}

#[test]
fn has_no_label_anchor_without_a_usable_piece() {
    assert_eq!(label_anchor(&[]), None);
    assert_eq!(label_anchor(&[vec![point(0.0, 0.0)]]), None);
}
