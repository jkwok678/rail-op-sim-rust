use rail_sim::types::{TrainStatus, WaitReason};
use rail_sim::view_types::TrainView;

use super::TrainMenuItemId as Id;
use super::*;
use crate::test_fixtures::train_view;

fn enabled(train: &TrainView, rows: usize) -> Vec<Id> {
    train_menu_items(train, rows)
        .into_iter()
        .filter(|item| item.enabled)
        .map(|item| item.id)
        .collect()
}

fn controlled() -> TrainView {
    TrainView {
        signaller_control: true,
        ..train_view()
    }
}

fn labels(train: &TrainView) -> Vec<String> {
    train_menu_items(train, 0)
        .into_iter()
        .map(|item| item.label)
        .collect()
}

#[test]
fn lists_every_order_in_three_groups() {
    assert_eq!(
        labels(&train_view()),
        [
            "Take Signaller Control",
            "Restore Timetable Control",
            "Move Forwards",
            "Change Direction",
            "Pass Red Signal",
            "Step Forward",
            "Stop",
            "Signaller Join",
            "Skip Timetabled Actions…",
            "Become New Service Early…",
            "Set Reminder…",
            "Set Note…",
            "Remove Train",
        ]
    );
    let groups: Vec<_> = train_menu_items(&train_view(), 0)
        .iter()
        .map(|item| item.group)
        .collect();
    assert_eq!(groups, [1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3]);
}

#[test]
fn names_the_follow_on_and_an_existing_note() {
    let train = TrainView {
        follow_on_service_ref: Some("2B02".to_owned()),
        reminder: Some("Hold".to_owned()),
        ..train_view()
    };
    let labels = labels(&train);
    assert!(labels.contains(&"Become 2B02 Early…".to_owned()));
    assert!(labels.contains(&"Edit Note…".to_owned()));
}

#[test]
fn offers_a_timetabled_train_control_and_its_timetable() {
    assert_eq!(
        enabled(&train_view(), 3),
        [
            Id::TakeControl,
            Id::SkipActions,
            Id::SetActionReminder,
            Id::SetReminder
        ]
    );
    assert_eq!(
        enabled(&train_view(), 2),
        [Id::TakeControl, Id::SetActionReminder, Id::SetReminder]
    );
}

#[test]
fn offers_a_controlled_stopped_train_its_movements() {
    assert_eq!(
        enabled(&controlled(), 3),
        [
            Id::MoveForwards,
            Id::ChangeDirection,
            Id::StepForward,
            Id::SetReminder,
            Id::RemoveTrain
        ]
    );
    let moving = TrainView {
        speed_kmh: 20.0,
        signaller_mode: SignallerMode::Move,
        ..controlled()
    };
    assert_eq!(enabled(&moving, 3), [Id::Stop, Id::SetReminder]);
}

#[test]
fn lets_a_train_at_a_red_pass_it_but_not_step() {
    let held = TrainView {
        status: TrainStatus::Waiting,
        wait: Some(WaitReason::Signal),
        train_ahead: true,
        can_restore_timetable: true,
        ..controlled()
    };
    let ids = enabled(&held, 3);
    assert!(ids.contains(&Id::PassRed));
    assert!(ids.contains(&Id::SignallerJoin));
    assert!(ids.contains(&Id::RestoreTimetable));
    assert!(!ids.contains(&Id::StepForward));
}

#[test]
fn offers_repair_for_a_failed_train_which_cannot_move() {
    let failed = TrainView {
        failed: true,
        ..controlled()
    };
    let ids = enabled(&failed, 0);
    assert!(ids.contains(&Id::RepairTrain));
    assert!(!ids.contains(&Id::MoveForwards));
    assert!(!ids.contains(&Id::StepForward));
}

#[test]
fn removes_a_wreck_without_asking() {
    let wreck = TrainView {
        status: TrainStatus::Crashed,
        ..train_view()
    };
    assert_eq!(enabled(&wreck, 3), [Id::SetReminder, Id::RemoveTrain]);
    assert_eq!(
        train_menu_action(Id::RemoveTrain, &wreck),
        TrainMenuAction::Command(SimCommand::RemoveTrain { train_id: wreck.id })
    );
    assert_eq!(
        train_menu_action(Id::RemoveTrain, &controlled()),
        TrainMenuAction::Dialog(TrainDialogKind::RemoveTrain)
    );
}

#[test]
fn keeps_the_menu_inside_the_window() {
    assert_eq!(
        clamp_menu_position((10.0, 20.0), (1280.0, 800.0), 380.0),
        (10.0, 20.0)
    );
    assert_eq!(
        clamp_menu_position((1270.0, 790.0), (1280.0, 800.0), 380.0),
        (1048.0, 412.0)
    );
    assert_eq!(
        clamp_menu_position((0.0, 0.0), (100.0, 100.0), 380.0),
        (8.0, 8.0)
    );
}

#[test]
fn moves_round_the_items_that_can_be_chosen() {
    let items = train_menu_items(&train_view(), 0);
    let enabled: Vec<_> = (0..items.len())
        .filter(|&i| items.get(i).is_some_and(|item| item.enabled))
        .collect();
    let first = enabled.first().copied();
    let last = enabled.last().copied();
    assert_eq!(next_menu_item(&items, None, MenuKey::Down), first);
    assert_eq!(next_menu_item(&items, None, MenuKey::Up), last);
    assert_eq!(next_menu_item(&items, last, MenuKey::Down), first);
    assert_eq!(next_menu_item(&items, first, MenuKey::End), last);
    assert_eq!(next_menu_item(&[], None, MenuKey::Home), None);
}
