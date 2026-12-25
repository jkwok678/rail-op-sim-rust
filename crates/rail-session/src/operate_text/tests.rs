use rail_sim::types::{RunState, TrainStatus, WaitReason};
use rail_sim::view_types::TrainView;

use super::*;
use crate::test_fixtures::{sim_view, train_view};

fn waiting_for(wait: WaitReason) -> TrainView {
    TrainView {
        status: TrainStatus::Waiting,
        wait: Some(wait),
        ..train_view()
    }
}

fn status(status: TrainStatus) -> TrainView {
    TrainView {
        status,
        ..train_view()
    }
}

#[test]
fn names_the_run_state() {
    assert_eq!(run_label(Some(RunState::Prestart)), "Ready to start");
    assert_eq!(run_label(Some(RunState::Running)), "Running");
    assert_eq!(run_label(None), "Loading");
}

#[test]
fn writes_speeds_as_multipliers() {
    let labels: Vec<_> = [0.0625, 0.125, 0.25, 0.5, 1.0, 16.0]
        .into_iter()
        .map(speed_label)
        .collect();
    assert_eq!(labels, ["×1/16", "×⅛", "×¼", "×½", "×1", "×16"]);
}

#[test]
fn says_what_a_train_is_doing() {
    let running = TrainView {
        speed_kmh: 87.4,
        ..train_view()
    };
    assert_eq!(train_status_label(&running), "87 km/h");
    let cases = [
        (waiting_for(WaitReason::Signal), "At signal"),
        (waiting_for(WaitReason::Signaller), "Signaller hold"),
        (waiting_for(WaitReason::Power), "No power"),
        (status(TrainStatus::Dwelling), "At platform"),
        (status(TrainStatus::Spad), "SPAD"),
        (status(TrainStatus::Derailed), "Derailed"),
    ];
    for (train, label) in cases {
        assert_eq!(train_status_label(&train), label);
    }
}

#[test]
fn says_a_train_has_failed_until_it_is_wrecked() {
    let failed = TrainView {
        failed: true,
        ..train_view()
    };
    assert_eq!(train_status_label(&failed), "Failed");
    assert!(needs_attention(&failed));
    let crashed = TrainView {
        status: TrainStatus::Crashed,
        ..failed
    };
    assert_eq!(train_status_label(&crashed), "Crashed");
}

#[test]
fn flags_trains_that_need_the_signaller() {
    let controlled = TrainView {
        signaller_control: true,
        ..train_view()
    };
    for train in [
        waiting_for(WaitReason::Signal),
        waiting_for(WaitReason::Power),
        controlled,
        status(TrainStatus::Crashed),
        status(TrainStatus::Derailed),
    ] {
        assert!(needs_attention(&train), "{train:?}");
    }
    assert!(!needs_attention(&waiting_for(WaitReason::Train)));
    assert!(!needs_attention(&train_view()));
}

#[test]
fn writes_the_status_bar_clock() {
    assert_eq!(
        status_clock_text(&sim_view()),
        "· 06:00:00 ×1 — Ready to start"
    );
}
