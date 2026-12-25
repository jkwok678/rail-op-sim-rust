//! The orders in a train's menu, and which can be given.

use rail_sim::types::{SimCommand, TrainId, TrainStatus, WaitReason};
use rail_sim::view_types::{SignallerMode, TrainView};

use crate::operate_text::is_wrecked;
use crate::session::TrainDialogKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainMenuItemId {
    TakeControl,
    RestoreTimetable,
    MoveForwards,
    ChangeDirection,
    PassRed,
    StepForward,
    Stop,
    SignallerJoin,
    RepairTrain,
    SkipActions,
    BecomeNewService,
    SetActionReminder,
    SetReminder,
    RemoveTrain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrainMenuItem {
    pub id: TrainMenuItemId,
    pub label: String,
    pub enabled: bool,
    pub destructive: bool,
    /// A separator goes between groups.
    pub group: u8,
}

/// What choosing an item does.
#[derive(Debug, Clone, PartialEq)]
pub enum TrainMenuAction {
    Command(SimCommand),
    Dialog(TrainDialogKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrainMenuHeader {
    pub menu_label: String,
    pub headcode: String,
    /// "Signaller" or "Timetable".
    pub control: &'static str,
    pub signaller_control: bool,
}

pub fn train_menu_header(train: &TrainView) -> TrainMenuHeader {
    TrainMenuHeader {
        menu_label: format!("Controls for {}", train.headcode),
        headcode: train.headcode.clone(),
        control: if train.signaller_control {
            "Signaller"
        } else {
            "Timetable"
        },
        signaller_control: train.signaller_control,
    }
}

fn item(group: u8, id: TrainMenuItemId, label: impl Into<String>, enabled: bool) -> TrainMenuItem {
    TrainMenuItem {
        id,
        label: label.into(),
        enabled,
        destructive: false,
        group,
    }
}

#[derive(Clone, Copy)]
struct Context<'a> {
    train: &'a TrainView,
    alive: bool,
    stopped: bool,
    controlled: bool,
}

fn control_items(context: Context<'_>) -> [TrainMenuItem; 2] {
    use TrainMenuItemId as Id;
    let Context {
        train,
        alive,
        controlled,
        ..
    } = context;
    [
        item(
            1,
            Id::TakeControl,
            "Take Signaller Control",
            alive && !controlled,
        ),
        item(
            1,
            Id::RestoreTimetable,
            "Restore Timetable Control",
            alive && controlled && train.can_restore_timetable,
        ),
    ]
}

fn movement_items(context: Context<'_>) -> Vec<TrainMenuItem> {
    use TrainMenuItemId as Id;
    let Context {
        train,
        alive,
        stopped,
        controlled,
    } = context;
    let can_move = alive && controlled;
    let can_stop_action = can_move && stopped;
    let waiting_for = train.wait.filter(|_| train.status == TrainStatus::Waiting);
    let no_power = stopped && (train.failed || waiting_for == Some(WaitReason::Power));
    let blocked = no_power
        || matches!(
            train.wait,
            Some(WaitReason::Signal | WaitReason::Train | WaitReason::Buffers | WaitReason::Power)
        );
    let mut items = vec![
        item(
            2,
            Id::MoveForwards,
            "Move Forwards",
            can_move && train.signaller_mode != SignallerMode::Move && !no_power,
        ),
        item(2, Id::ChangeDirection, "Change Direction", can_stop_action),
        item(
            2,
            Id::PassRed,
            "Pass Red Signal",
            can_stop_action && waiting_for == Some(WaitReason::Signal) && !no_power,
        ),
        item(
            2,
            Id::StepForward,
            "Step Forward",
            can_stop_action && !blocked,
        ),
        item(
            2,
            Id::Stop,
            "Stop",
            can_move && (train.signaller_mode != SignallerMode::Stop || !stopped),
        ),
        item(
            2,
            Id::SignallerJoin,
            "Signaller Join",
            can_stop_action && train.train_ahead,
        ),
    ];
    if train.failed && alive {
        items.push(item(
            2,
            Id::RepairTrain,
            "Repair Failed Train",
            can_stop_action,
        ));
    }
    items
}

fn timetable_items(context: Context<'_>, row_count: usize) -> [TrainMenuItem; 5] {
    use TrainMenuItemId as Id;
    let Context {
        train,
        alive,
        stopped,
        controlled,
    } = context;
    let in_timetable = alive && !controlled;
    let follow_on = train
        .follow_on_service_ref
        .as_deref()
        .filter(|r| !r.is_empty());
    let become_label = follow_on.map_or_else(
        || "Become New Service Early…".to_owned(),
        |service| format!("Become {service} Early…"),
    );
    let has_note = train.reminder.as_deref().is_some_and(|r| !r.is_empty());
    [
        item(
            3,
            Id::SkipActions,
            "Skip Timetabled Actions…",
            in_timetable && stopped && !train.working_done && train.timetable_index + 2 < row_count,
        ),
        item(
            3,
            Id::BecomeNewService,
            become_label,
            in_timetable && train.follow_on_service_ref.is_some(),
        ),
        item(
            3,
            Id::SetActionReminder,
            "Set Reminder…",
            in_timetable && !train.working_done && train.timetable_index < row_count,
        ),
        item(
            3,
            Id::SetReminder,
            if has_note {
                "Edit Note…"
            } else {
                "Set Note…"
            },
            true,
        ),
        TrainMenuItem {
            destructive: true,
            ..item(
                3,
                Id::RemoveTrain,
                "Remove Train",
                !alive || (controlled && stopped),
            )
        },
    ]
}

pub fn train_menu_items(train: &TrainView, row_count: usize) -> Vec<TrainMenuItem> {
    let context = Context {
        train,
        alive: !is_wrecked(train.status),
        stopped: train.speed_kmh < 0.01,
        controlled: train.signaller_control,
    };
    let mut items = control_items(context).to_vec();
    items.extend(movement_items(context));
    items.extend(timetable_items(context, row_count));
    items
}

pub fn train_menu_action(id: TrainMenuItemId, train: &TrainView) -> TrainMenuAction {
    use TrainDialogKind as Kind;
    use TrainMenuItemId as Id;
    let train_id: TrainId = train.id;
    let command = match id {
        Id::TakeControl => SimCommand::TakeControl { train_id },
        Id::RestoreTimetable => SimCommand::RestoreTimetable { train_id },
        Id::MoveForwards => SimCommand::MoveForwards { train_id },
        Id::ChangeDirection => SimCommand::ChangeDirection { train_id },
        Id::PassRed => SimCommand::PassRed { train_id },
        Id::StepForward => SimCommand::StepForward { train_id },
        Id::Stop => SimCommand::Stop { train_id },
        Id::SignallerJoin => SimCommand::SignallerJoin { train_id },
        Id::RepairTrain => SimCommand::RepairTrain { train_id },
        // why: a wreck is removed without asking.
        Id::RemoveTrain if is_wrecked(train.status) => SimCommand::RemoveTrain { train_id },
        Id::RemoveTrain => return TrainMenuAction::Dialog(Kind::RemoveTrain),
        Id::SkipActions => return TrainMenuAction::Dialog(Kind::SkipActions),
        Id::BecomeNewService => return TrainMenuAction::Dialog(Kind::BecomeNewService),
        Id::SetActionReminder => return TrainMenuAction::Dialog(Kind::SetActionReminder),
        Id::SetReminder => return TrainMenuAction::Dialog(Kind::SetReminder),
    };
    TrainMenuAction::Command(command)
}

pub const MENU_WIDTH: f32 = 224.0;
/// why: used until the menu has been measured.
pub const DEFAULT_MENU_HEIGHT: f32 = 380.0;
const EDGE_MARGIN: f32 = 8.0;

/// Where the menu's top left goes, so that it stays in the window.
pub fn clamp_menu_position(at: (f32, f32), viewport: (f32, f32), menu_height: f32) -> (f32, f32) {
    let clamp = |at: f32, space: f32| at.min(space - EDGE_MARGIN).max(EDGE_MARGIN);
    (
        clamp(at.0, viewport.0 - MENU_WIDTH),
        clamp(at.1, viewport.1 - menu_height),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Home,
    End,
}

/// The item the key moves to, passing over those that cannot be chosen.
pub fn next_menu_item(
    items: &[TrainMenuItem],
    current: Option<usize>,
    key: MenuKey,
) -> Option<usize> {
    let enabled: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| item.enabled.then_some(i))
        .collect();
    let count = enabled.len();
    if count == 0 {
        return None;
    }
    let at = current.and_then(|current| enabled.iter().position(|&i| i == current));
    let next = match key {
        MenuKey::Down => at.map_or(0, |at| (at + 1) % count),
        MenuKey::Up => at.map_or(count - 1, |at| (at + count - 1) % count),
        MenuKey::Home => 0,
        MenuKey::End => count - 1,
    };
    enabled.get(next).copied()
}

#[cfg(test)]
mod tests;
