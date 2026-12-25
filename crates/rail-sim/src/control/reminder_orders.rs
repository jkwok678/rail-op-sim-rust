//! Notes on a train, and reminders on the actions of its timetable.

use rail_core::js;
use rail_core::timetable::Action;

use super::{NOT_FOUND, Outcome, Refusal, controllable, refuse};
use crate::context::{Reader, RunnerContext};
use crate::log::LineMark;
use crate::service_index::ServiceIndex;
use crate::timetable::{actions_of, has_arrived, train_timetable_rows};
use crate::types::{
    ActionReminder, CommandResult, Train, TrainControl, TrainId, TrainTimetableRow,
};

/// The place of the action in the train's service, if it can be given a reminder.
fn validate_reminder_action(
    services: &ServiceIndex,
    train: &Train,
    index: i64,
) -> Result<usize, Refusal> {
    let w = &train.working;
    let found = usize::try_from(index)
        .ok()
        .filter(|&index| !w.done && index >= w.index)
        .and_then(|index| Some((index, actions_of(services, w).get(index)?)));
    let Some((index, action)) = found else {
        return refuse("That action has already happened or is not in the timetable.");
    };
    if matches!(action, Action::FinishJoin(_)) {
        return refuse(
            "Reminders cannot be given for a join. Set one on 'joined by' for the joining train.",
        );
    }
    if action.warning() {
        return refuse("There is already a warning at this action, so a reminder is not needed.");
    }
    Ok(index)
}

fn row_text(row: &TrainTimetableRow) -> String {
    match &row.time {
        Some(time) => format!("{time} {}", row.label),
        None => row.label.clone(),
    }
}

/// Whether the reminder is for a departure, and the words for where it is.
fn resolve_reminder_row(
    reader: Reader<'_>,
    train: &Train,
    index: usize,
    departure: bool,
) -> Result<(bool, String), Refusal> {
    let rows = train_timetable_rows(reader, train);
    let row = rows.get(index);
    let Some(split) = row.and_then(|row| row.split.as_ref()) else {
        if departure {
            return refuse("That action has no separate departure.");
        }
        return Ok((false, row.map(row_text).unwrap_or_default()));
    };
    // why: once the train has arrived, RailOS lists only the departure of its stop.
    let departing = departure || (index == train.working.index && has_arrived(reader, train));
    let shown = if departing {
        &split.departure
    } else {
        &split.arrival
    };
    Ok((departing, row_text(shown)))
}

/// why: RailOS `ReminderListBoxMouseUp` (InterfaceUnit.cpp:14691). A reminder is never taken back, and setting it twice changes nothing.
pub(super) fn set_action_reminder(
    ctx: &mut RunnerContext<'_>,
    id: TrainId,
    index: i64,
    departure: bool,
) -> Outcome {
    controllable(ctx.state, id, "be given a reminder")?;
    let train = &ctx.state.trains[id];
    if train.control != TrainControl::Timetable {
        return refuse("Restore timetable control before setting a reminder.");
    }
    let index = validate_reminder_action(ctx.services, train, index)?;
    let (departing, place) = resolve_reminder_row(ctx.reader(), train, index, departure)?;
    let reminder = ActionReminder {
        service: train.working.service.clone(),
        index,
        departure: departing,
    };
    if train.action_reminders.contains(&reminder) {
        return Ok(CommandResult::done_saying(
            "A reminder is already set at this action.",
        ));
    }
    let line = format!("{} Reminder set at event '{place}'.", train.headcode);
    ctx.state.trains[id].action_reminders.push(reminder);
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

pub(super) fn set_reminder(
    ctx: &mut RunnerContext<'_>,
    id: TrainId,
    reminder: Option<&str>,
) -> Outcome {
    let Some(train) = ctx.state.trains.find_mut(id) else {
        return refuse(NOT_FOUND);
    };
    let trimmed = js::trim(reminder.unwrap_or_default());
    let (kept, line) = if trimmed.is_empty() {
        (None, format!("{} reminder cleared", train.headcode))
    } else {
        let line = format!("{} reminder set: \"{trimmed}\"", train.headcode);
        (Some(trimmed.to_owned()), line)
    };
    train.reminder = kept;
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}
