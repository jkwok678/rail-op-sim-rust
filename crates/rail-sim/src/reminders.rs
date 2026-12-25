//! The mark a timetabled action's log line gets.

use crate::log::LineMark;
use crate::types::Train;

/// The mark for a train's next action.
///
/// why: RailOS `LogAction` (TrainUnit.cpp:5971) turns the first timetabled line of a chosen action
/// into a reminder, and clears it (6081) so a repeat of the service is not reminded. A `W` action
/// is never also a reminder, because setting one there is refused.
pub fn mark_of(train: &mut Train, warned: bool, departing: bool) -> LineMark {
    if warned {
        return LineMark::Warning;
    }
    let working = &train.working;
    let at = train.action_reminders.iter().position(|r| {
        // why: a stop with one time listed is a single reminder, so one set after the train arrived is still due at the departure.
        r.service == working.service && r.index == working.index && (departing || !r.departure)
    });
    match at {
        Some(at) => {
            train.action_reminders.remove(at);
            LineMark::Reminder
        }
        None => LineMark::None,
    }
}

#[cfg(test)]
mod tests;
