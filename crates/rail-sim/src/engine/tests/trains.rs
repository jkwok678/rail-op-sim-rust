use crate::fixtures::play::*;
use crate::fixtures::{Session, TRAIN, cell, line, track_at};
use crate::types::{RouteKind, TrainId, TrainStatus};
use rail_core::timetable::TrainSpec;

fn at_the_left(tokens: &str) -> (Session, TrainId) {
    let mut s = running(&line(tokens));
    let id = s.add_train(cell(1, 0), cell(2, 0));
    (s, id)
}

#[test]
fn a_route_lets_a_waiting_train_go_and_is_taken_away_under_it() {
    let (mut s, id) = at_the_left("X-->--X");
    s.advance(5.0);
    try_route(&mut s, 3, 6, RouteKind::Preferred);
    s.advance(5.0);
    assert!(s.train(id).speed > 0.0);
    s.advance(300.0);
    assert!(s.state().trains.is_empty());
    assert!(s.state().routes.is_empty());
}

#[test]
fn an_automatic_route_stays_after_the_train_has_gone() {
    let (mut s, _) = at_the_left("X-->--X");
    try_route(&mut s, 3, 6, RouteKind::Auto);
    s.advance(300.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().routes.len(), 1);
}

#[test]
fn a_signal_goes_back_to_red_behind_a_train() {
    let (mut s, _) = at_the_left("X-->------X");
    try_route(&mut s, 3, 10, RouteKind::Auto);
    s.advance(20.0);
    assert_eq!(s.view().signals[0].aspect, 0);
}

#[test]
fn a_train_keeps_to_a_speed_limit() {
    let mut map = line("X------------X");
    for gx in 1..=12 {
        map.set_main_speed(track_at(&map, gx, 0), 40.0);
    }
    let mut s = running(&map);
    let id = s.add_train(cell(1, 0), cell(2, 0));
    let mut top: f64 = 0.0;
    for _ in 0..100 {
        s.advance(1.0);
        // why: one that has left is no longer there to ask.
        top = top.max(s.state().trains.find(id).map_or(0.0, |train| train.speed));
    }
    assert!(top * 3.6 <= 40.0 + 1e-6);
    assert!(top * 3.6 > 39.0);
}

#[test]
fn a_train_enters_from_an_exit_at_speed() {
    let mut s = running(&line("X---------X"));
    let spec = TrainSpec {
        start_speed_kmh: 60.0,
        ..TRAIN
    };
    let id = s.add_train_as(cell(0, 0), cell(1, 0), &spec);
    assert!(close(s.train(id).speed * 3.6, 60.0));
    s.advance(10.0);
    assert!(s.front_cell(id).gx > 0);
}

#[test]
fn a_signal_gone_red_too_close_to_stop_at_is_passed_and_counted() {
    let (mut s, id) = at_the_left("X--->------X");
    try_route(&mut s, 4, 11, RouteKind::Auto);
    while !(s.front_cell(id).gx == 3 && s.train(id).front_m > 92.0) {
        s.advance(0.1);
    }
    s.add_train(cell(7, 0), cell(8, 0));
    s.advance(5.0);
    assert_eq!(s.train(id).status, TrainStatus::Spad);
    assert_eq!(s.train(id).speed, 0.0);
    assert_eq!(s.state().counters.spads, 1.0);
}

#[test]
fn the_view_lays_a_train_back_from_its_front() {
    let (s, _) = at_the_left("X----X");
    let view = s.view();
    let segs = view.trains[0].segs.iter().map(|s| (s.gx, s.from, s.to));
    assert_eq!(segs.collect::<Vec<_>>(), [(1, 0.0, 1.0), (2, 0.0, 1.0)]);
}

#[test]
fn a_train_stays_two_cells_long_over_short_track() {
    let mut map = line("X------------X");
    for gx in 0..=13 {
        map.set_main_length(track_at(&map, gx, 0), 40.0);
    }
    let mut s = running(&map);
    let id = s.add_train(cell(1, 0), cell(2, 0));
    let mut reached = 0;
    for _ in 0..40 {
        s.advance(0.5);
        let on_railway = s.state().trains.find(id).is_some();
        if on_railway {
            reached = s.front_cell(id).gx;
        }
        if !on_railway || reached >= 13 {
            break;
        }
        let view = s.view();
        let cells: f64 = view.trains[0].segs.iter().map(|s| s.to - s.from).sum();
        assert!(close(cells, 2.0), "{cells} cells");
        assert!(s.train(id).segs.len() <= 3);
    }
    assert!(reached > 4);
}
