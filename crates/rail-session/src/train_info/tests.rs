use rail_sim::types::{TrainStatus, TrainTimetableRow, TrainTimetableState, WaitReason};
use rail_sim::view_types::TrainView;

use super::*;
use crate::test_fixtures::{seg, train_view};

fn train() -> TrainView {
    TrainView {
        description: "London to Brighton".to_owned(),
        speed_kmh: 84.6,
        segs: vec![seg(2, 3, 0.2, 1.0), seg(3, 3, 0.0, 0.6)],
        next: "arr Brighton 06:30".to_owned(),
        timetable_index: 1,
        ..train_view()
    }
}

fn basic(train: &TrainView) -> HoveredTrainInfo {
    hovered_train_info(
        train,
        TrainInfoOptions {
            timetable_rows: &[],
            show_basic: true,
            show_timetable: false,
        },
    )
}

fn rows() -> Vec<TrainTimetableRow> {
    [("06:00", "start"), ("06:30", "arr Brighton")]
        .map(|(time, label)| TrainTimetableRow {
            time: Some(time.to_owned()),
            label: label.to_owned(),
            split: None,
        })
        .to_vec()
}

#[test]
fn finds_the_train_occupying_the_hovered_cell() {
    let trains = [train()];
    assert_eq!(find_train_at(&trains, 2, 3), trains.first());
    assert_eq!(find_train_at(&trains, 3, 3), trains.first());
    assert_eq!(find_train_at(&trains, 4, 3), None);
    assert_eq!(find_train_at(&[], 2, 3), None);
}

#[test]
fn skips_a_segment_waiting_outside_an_exit() {
    let trains = [TrainView {
        segs: vec![seg(0, 0, 0.0, 0.0)],
        ..train()
    }];
    assert_eq!(find_train_at(&trains, 0, 0), None);
}

#[test]
fn takes_the_headcode_description_speed_and_next_action() {
    let info = basic(&train());
    assert_eq!(info.title(), "1A01 · London to Brighton");
    assert_eq!(
        info.status_line().as_deref(),
        Some("85 km/h · arr Brighton 06:30")
    );
    assert_eq!(info.random_delay_line(), None);
    assert_eq!(info.note_line(), None);
    assert_eq!(info.timetable, None);
}

#[test]
fn leaves_out_an_empty_description_and_next() {
    let info = basic(&TrainView {
        description: String::new(),
        next: String::new(),
        ..train()
    });
    assert_eq!((info.description, info.next), (None, None));
}

#[test]
fn uses_the_waiting_reason_when_stationary() {
    let info = basic(&TrainView {
        status: TrainStatus::Waiting,
        wait: Some(WaitReason::Signal),
        speed_kmh: 0.0,
        ..train()
    });
    assert_eq!(info.status_label.as_deref(), Some("At signal"));
}

#[test]
fn drops_next_when_crashed_or_finished() {
    for (status, label) in [
        (TrainStatus::Crashed, "Crashed"),
        (TrainStatus::Finished, "Finished"),
    ] {
        let info = basic(&TrainView {
            status,
            next: label.to_lowercase(),
            ..train()
        });
        assert_eq!(info.status_label.as_deref(), Some(label));
        assert_eq!(info.next, None);
    }
}

#[test]
fn shows_control_note_and_delay_with_the_basic_info_only() {
    let train = TrainView {
        signaller_control: true,
        reminder: Some("Check route".to_owned()),
        random_delay_mins: Some(4.0),
        ..train()
    };
    let info = basic(&train);
    assert!(info.signaller_control);
    assert_eq!(info.note_line().as_deref(), Some("Note: Check route"));
    assert_eq!(
        info.random_delay_line().as_deref(),
        Some("Total random delay 4 minutes")
    );
}

#[test]
fn can_show_only_the_timetable() {
    let rows = rows();
    let info = hovered_train_info(
        &TrainView {
            signaller_control: true,
            random_delay_mins: Some(4.0),
            ..train()
        },
        TrainInfoOptions {
            timetable_rows: &rows,
            show_basic: false,
            show_timetable: true,
        },
    );
    assert_eq!(info.title(), "1A01");
    assert_eq!(info.status_line(), None);
    assert!(!info.signaller_control);
    assert_eq!(info.random_delay_line(), None);
    let states: Vec<_> = info
        .timetable
        .into_iter()
        .flatten()
        .map(|entry| entry.state)
        .collect();
    assert_eq!(
        states,
        [TrainTimetableState::Done, TrainTimetableState::Next]
    );
}
