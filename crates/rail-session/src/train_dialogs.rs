//! What the dialogs for one train say, offer and send.

use rail_core::js;
use rail_sim::types::{SimCommand, TrainId, TrainTimetableRow};
use rail_sim::view_types::TrainView;

use crate::session::TrainDialogKind;

pub const CANCEL: &str = "Cancel";
/// The note dialog's button that takes the note off.
pub const CLEAR: &str = "Clear";
pub const NOTE_PLACEHOLDER: &str = "e.g. Hold at platform 2 for connection";
pub const NO_LATER_ACTIONS: &str = "No later timetable actions available.";
pub const ACTION_LIST_LABEL: &str = "Timetable actions";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrainDialogText {
    /// The headcode follows, after " — ".
    pub title: &'static str,
    pub headcode: String,
    pub description: String,
    pub confirm: String,
    pub destructive: bool,
}

fn follow_on(train: &TrainView) -> Option<&str> {
    train
        .follow_on_service_ref
        .as_deref()
        .filter(|service| !service.is_empty())
}

pub fn train_dialog_text(kind: TrainDialogKind, train: &TrainView) -> TrainDialogText {
    let headcode = &train.headcode;
    let (title, description, confirm) = match kind {
        TrainDialogKind::SkipActions => (
            "Skip Timetabled Actions",
            "Choose the next timetabled action for this train to resume from.".to_owned(),
            "Skip to selected".to_owned(),
        ),
        TrainDialogKind::SetActionReminder => (
            "Set Reminder",
            "Choose the action to be reminded of. When it happens, it shows with the warnings. A reminder cannot be taken back.".to_owned(),
            "Set reminder".to_owned(),
        ),
        TrainDialogKind::BecomeNewService => (
            "Become Follow-On Service Early",
            follow_on(train).map_or_else(
                || "No follow-on service is available at this location.".to_owned(),
                |service| format!("Skip remaining events on {headcode} and become follow-on service {service} at this location?"),
            ),
            format!(
                "Become {}",
                train.follow_on_service_ref.as_deref().unwrap_or("service")
            ),
        ),
        TrainDialogKind::RemoveTrain => (
            "Remove Train",
            format!("{headcode} will be removed from the railway. Proceed?"),
            "Remove train".to_owned(),
        ),
        TrainDialogKind::SetReminder => (
            "Set Note",
            "Attach a short signaller note shown on the train list and tooltip.".to_owned(),
            "Save".to_owned(),
        ),
    };
    TrainDialogText {
        title,
        headcode: headcode.clone(),
        description,
        confirm,
        destructive: kind == TrainDialogKind::RemoveTrain,
    }
}

/// A line of a dialog's list of timetable actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionChoice {
    pub time: String,
    pub label: String,
    /// The index of the action in the timetable.
    pub action: usize,
    /// why: a stop is offered twice, once to arrive and once to leave.
    pub departure: bool,
}

fn choice(row: &TrainTimetableRow, action: usize, departure: bool) -> ActionChoice {
    ActionChoice {
        time: row.time.clone().unwrap_or_else(|| "—".to_owned()),
        label: row.label.clone(),
        action,
        departure,
    }
}

/// The actions a train can be skipped on to. The first starts as selected.
pub fn skip_choices(train: &TrainView, rows: &[TrainTimetableRow]) -> Vec<ActionChoice> {
    let last_skippable = rows.len().saturating_sub(1);
    rows.iter()
        .enumerate()
        .take(last_skippable)
        .skip(train.timetable_index + 1)
        .map(|(action, row)| choice(row, action, false))
        .collect()
}

/// The actions a reminder can be set for. The first starts as selected.
///
/// why: the choice is held as the action and not the place in the list, which shifts as the train carries on.
pub fn reminder_choices(train: &TrainView, rows: &[TrainTimetableRow]) -> Vec<ActionChoice> {
    let mut choices = Vec::new();
    for (action, row) in rows.iter().enumerate().skip(train.timetable_index) {
        let Some(split) = &row.split else {
            choices.push(choice(row, action, false));
            continue;
        };
        if !(action == train.timetable_index && train.arrived) {
            choices.push(choice(&split.arrival, action, false));
        }
        choices.push(choice(&split.departure, action, true));
    }
    choices
}

/// The list's choices for the dialogs that have one.
pub fn dialog_choices(
    kind: TrainDialogKind,
    train: &TrainView,
    rows: &[TrainTimetableRow],
) -> Option<Vec<ActionChoice>> {
    match kind {
        TrainDialogKind::SkipActions => Some(skip_choices(train, rows)),
        TrainDialogKind::SetActionReminder => Some(reminder_choices(train, rows)),
        TrainDialogKind::BecomeNewService
        | TrainDialogKind::SetReminder
        | TrainDialogKind::RemoveTrain => None,
    }
}

/// What the confirm button sends, or `None` while it is disabled.
pub fn dialog_command(
    kind: TrainDialogKind,
    train: &TrainView,
    selected: Option<&ActionChoice>,
    note: &str,
) -> Option<SimCommand> {
    let train_id = train.id;
    match kind {
        TrainDialogKind::SkipActions => Some(SimCommand::SkipActions {
            train_id,
            to_index: i64::try_from(selected?.action).ok()?,
        }),
        TrainDialogKind::SetActionReminder => Some(SimCommand::SetActionReminder {
            train_id,
            index: i64::try_from(selected?.action).ok()?,
            departure: selected?.departure,
        }),
        TrainDialogKind::BecomeNewService => {
            follow_on(train).map(|_| SimCommand::BecomeNewService { train_id })
        }
        TrainDialogKind::RemoveTrain => Some(SimCommand::RemoveTrain { train_id }),
        TrainDialogKind::SetReminder => Some(note_command(train_id, note)),
    }
}

/// Saving a blank note takes it off.
pub fn note_command(train_id: TrainId, note: &str) -> SimCommand {
    let note = js::trim(note);
    SimCommand::SetReminder {
        train_id,
        reminder: (!note.is_empty()).then(|| note.to_owned()),
    }
}

/// Whether the note dialog offers to clear.
pub fn has_note(train: &TrainView) -> bool {
    train.reminder.as_deref().is_some_and(|r| !r.is_empty())
}

#[cfg(test)]
mod tests;
