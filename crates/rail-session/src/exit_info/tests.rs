use rail_sim::types::{RunState, TrainStatus, WaitReason};
use rail_sim::view_types::{ExitArrivalView, SimView, TrainView, ViewSeg};

use super::*;
use crate::test_fixtures::{seg, sim_view, train_view};

fn train(segment: ViewSeg) -> TrainView {
    TrainView {
        headcode: "2H07".to_owned(),
        description: "Barton stopper".to_owned(),
        status: TrainStatus::Waiting,
        wait: Some(WaitReason::Signal),
        segs: vec![segment],
        ..train_view()
    }
}

fn arrival(gx: i32, description: &str) -> ExitArrivalView {
    ExitArrivalView {
        gx,
        gy: 0,
        headcode: "1A01".to_owned(),
        description: description.to_owned(),
        due: 6.0 * 3600.0 + 5.0 * 60.0,
    }
}

fn running_at(time: f64, run: RunState, description: &str) -> SimView {
    SimView {
        time,
        run,
        arrivals: vec![arrival(0, description)],
        ..sim_view()
    }
}

fn status(view: &SimView) -> Option<String> {
    next_train_in(view, 0, 0).map(|next| next.status_label)
}

#[test]
fn shows_the_next_train_due_at_the_exit() {
    let view = running_at(6.0 * 3600.0, RunState::Running, "Ashfield stopper");
    let next = next_train_in(&view, 0, 0);
    assert_eq!(
        next.as_ref().map(NextTrain::title).as_deref(),
        Some("1A01 · Ashfield stopper")
    );
    assert_eq!(status(&view).as_deref(), Some("Due 06:05"));
}

#[test]
fn says_the_entry_is_occupied_once_the_train_is_overdue() {
    let view = running_at(6.0 * 3600.0 + 360.0, RunState::Running, "");
    let next = next_train_in(&view, 0, 0);
    assert_eq!(next.as_ref().map(NextTrain::title).as_deref(), Some("1A01"));
    assert_eq!(status(&view).as_deref(), Some("Due 06:05 · entry occupied"));
}

#[test]
fn does_not_call_an_overdue_train_held_before_the_clock_starts() {
    let view = running_at(6.0 * 3600.0 + 360.0, RunState::Prestart, "");
    assert_eq!(status(&view).as_deref(), Some("Due 06:05"));
}

#[test]
fn puts_a_train_waiting_outside_ahead_of_one_still_due() {
    let view = SimView {
        trains: vec![train(seg(0, 0, 0.0, 0.0))],
        ..running_at(6.0 * 3600.0, RunState::Running, "")
    };
    assert_eq!(
        next_train_in(&view, 0, 0),
        Some(NextTrain {
            headcode: "2H07".to_owned(),
            description: Some("Barton stopper".to_owned()),
            status_label: "Waiting to enter".to_owned(),
        })
    );
}

#[test]
fn ignores_trains_and_arrivals_at_other_exits() {
    let view = SimView {
        trains: vec![train(seg(9, 0, 0.0, 0.0)), train(seg(0, 0, 0.0, 0.4))],
        arrivals: vec![arrival(9, "")],
        ..sim_view()
    };
    assert_eq!(next_train_in(&view, 0, 0), None);
}
