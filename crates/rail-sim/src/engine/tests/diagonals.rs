use rail_core::map::RailMap;
use rail_core::timetable::{Cell, TrainSpec};
use rail_core::track::TrackKind;

use super::signaller::*;
use crate::fixtures::{
    Session, TRAIN, cell, crossed_diagonals, name_cells, place, service, session, session_with, t,
    timetable,
};
use crate::types::RouteKind::Preferred;
use crate::types::{SimCommand, TrainId, TrainStatus};

const RISING: (Cell, Cell) = (Cell { gx: 2, gy: 0 }, Cell { gx: 6, gy: 1 });
const FALLING: (Cell, Cell) = (Cell { gx: 5, gy: 0 }, Cell { gx: 0, gy: 1 });

fn set_line(s: &mut Session, (from, to): (Cell, Cell)) {
    assert_eq!(try_route(s, from, to, Preferred), done());
}

/// One diagonal across another, meeting at the corner between (2,2) and (3,3).
/// The rising one has a signal right at the corner, so a train that runs past
/// it is on the corner at once.
fn diagonal_cross() -> RailMap {
    let mut map = RailMap::new();
    let mut put = |gx, gy, kind, subtype| place(&mut map, gx, gy, kind, subtype);
    put(0, 0, TrackKind::Buffer, "BUFFERLEFTDOWN");
    put(1, 1, TrackKind::Straight, "STRAIGHTRIGHTUP");
    put(2, 2, TrackKind::Signal, "SIGNALRIGHTUP");
    put(3, 3, TrackKind::Straight, "STRAIGHTRIGHTUP");
    put(4, 4, TrackKind::Straight, "STRAIGHTRIGHTUP");
    put(5, 5, TrackKind::Buffer, "BUFFERRIGHTUP");
    put(0, 5, TrackKind::Buffer, "BUFFERLEFTUP");
    for gx in 1..=4 {
        put(gx, 5 - gx, TrackKind::Straight, "STRAIGHTLEFTUP");
    }
    put(5, 0, TrackKind::Buffer, "BUFFERRIGHTDOWN");
    map
}

/// A train that stands where it is put.
fn stand(s: &mut Session, rear: Cell, front: Cell) -> TrainId {
    let train = s.add_train(rear, front);
    s.train_mut(train).status = TrainStatus::Dwelling;
    train
}

fn assert_crashed(s: &Session, trains: &[TrainId], spads: f64) {
    for &train in trains {
        assert_eq!(s.train(train).status, TrainStatus::Crashed);
    }
    let counters = &s.state().counters;
    assert_eq!(counters.crashed_trains, trains.len() as f64);
    assert_eq!(counters.spads, spads);
}

#[test]
fn cancels_a_route_when_a_train_runs_across_it() {
    let mut s = session(&crossed_diagonals(false));
    set_line(&mut s, RISING);
    let train_id = s.add_train(cell(6, 0), cell(5, 0));
    run(&mut s);
    s.advance(60.0);
    assert_eq!(s.state().routes.len(), 1);
    s.handle(SimCommand::TakeControl { train_id });
    assert_eq!(s.handle(SimCommand::PassRed { train_id }), done());
    s.advance(60.0);
    assert!(s.state().routes.is_empty());
    let ran = "ran onto track that crosses a route";
    assert!(texts(&mut s).iter().any(|text| text.contains(ran)));
}

#[test]
fn does_not_stop_a_train_short_of_a_corner_another_train_holds() {
    let mut s = session(&crossed_diagonals(false));
    let standing = stand(&mut s, cell(4, 0), cell(3, 1));
    let train = s.add_train(cell(1, 0), cell(2, 0));
    run(&mut s);
    s.advance(60.0);
    assert_crashed(&s, &[train, standing], 0.0);
}

#[test]
fn crashes_both_trains_on_a_diagonal_when_a_third_runs_across_it() {
    let mut s = session(&crossed_diagonals(false));
    let clearing = stand(&mut s, cell(3, 1), cell(2, 1));
    let following = stand(&mut s, cell(5, 0), cell(4, 0));
    let train = s.add_train(cell(1, 0), cell(2, 0));
    run(&mut s);
    s.advance(60.0);
    assert_crashed(&s, &[train, clearing, following], 0.0);
}

#[test]
fn crashes_a_train_that_runs_past_a_red_signal_onto_a_held_corner() {
    let mut s = session(&diagonal_cross());
    let standing = stand(&mut s, cell(3, 2), cell(2, 3));
    let fast = TrainSpec {
        start_speed_kmh: 120.0,
        ..TRAIN
    };
    let train = s.add_train_as(cell(0, 0), cell(1, 1), &fast);
    run(&mut s);
    s.advance(5.0);
    assert_crashed(&s, &[train, standing], 1.0);
}

#[test]
fn holds_a_service_whose_start_a_route_crosses() {
    let actions = vec![
        start_new(t("06:00"), cell(4, 0), cell(3, 1)),
        finish_exit(t("06:05"), cell(0, 1)),
    ];
    let services = timetable(vec![service("1A01", actions)]);
    let mut s = session_with(&crossed_diagonals(false), services);
    set_line(&mut s, RISING);
    run(&mut s);
    s.advance(5.0);
    assert!(s.state().trains.is_empty());
    cancel(&mut s, RISING.0);
    s.advance(5.0);
    assert_eq!(s.state().trains.len(), 1);
}

/// 1A01 stands in Bay, past the corner; 2B02 waits at the signal before it.
#[test]
fn offers_calling_on_only_while_nothing_holds_the_other_diagonal() {
    let mut map = crossed_diagonals(true);
    name_cells(&mut map, &[5, 6, 7], 1, "Bay");
    let services = two_for_the_bay((cell(6, 1), cell(7, 1)), (cell(0, 0), cell(1, 0)));
    let mut s = session_with(&map, services);
    run(&mut s);
    s.advance(60.0);
    let allowed = |s: &Session| s.state().trains.iter().any(|t| t.calling_on_allowed);
    assert!(allowed(&s));

    set_line(&mut s, FALLING);
    s.advance(5.0);
    assert!(!allowed(&s));

    cancel(&mut s, FALLING.0);
    assert!(allowed(&s));
}
