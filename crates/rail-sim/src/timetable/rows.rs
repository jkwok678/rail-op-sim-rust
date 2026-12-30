//! A train's timetable in words.

use rail_core::numbers;
use rail_core::timetable::{
    Action, ServiceRef, SimTime, Stop, action_location, action_time, format_sim_time, repeat_offset,
};

use super::working::{actions_of, offset_of};
use crate::context::Reader;
use crate::service_index::ServiceIndex;
use crate::types::{
    Train, TrainStatus, TrainTimetableEntry, TrainTimetableRow, TrainTimetableSplit,
    TrainTimetableState,
};

pub fn next_action_text(reader: Reader<'_>, train: &Train) -> String {
    let w = &train.working;
    match train.status {
        TrainStatus::Crashed => return "crashed".to_owned(),
        TrainStatus::Derailed => return "derailed".to_owned(),
        TrainStatus::Running
        | TrainStatus::Dwelling
        | TrainStatus::Waiting
        | TrainStatus::Spad
        | TrainStatus::Finished => {}
    }
    if w.done {
        return "finished".to_owned();
    }
    match actions_of(reader.services, w).get(w.index) {
        Some(action) => describe_action(action, w.at.as_deref(), offset_of(reader.services, w)),
        None => String::new(),
    }
}

/// why: a kind with no short word gives the kind itself.
fn action_word(action: &Action) -> &'static str {
    match action {
        Action::Stop(_) => "arr",
        Action::Pass(_) => "pass",
        Action::ChangeDirection(_) => "reverse",
        Action::ChangeDescription(_) => "rename",
        Action::ChangeMaxSpeed(_) => "new max speed",
        Action::FrontSplit(_) | Action::RearSplit(_) => "split",
        Action::JoinedBy(_) => "joined by",
        Action::FinishNewService(_) => "next service",
        Action::FinishToShuttle(_) => "to shuttle",
        Action::FinishJoin(_) => "join",
        Action::FinishExit(_) => "exit",
        Action::FinishRemainHere(_) => "terminates",
        Action::FinishShuttleRemainHere(_) | Action::FinishShuttleNewService(_) => "shuttle",
        Action::StartNew(_)
        | Action::StartFromSplit(_)
        | Action::StartNewService(_)
        | Action::StartNewShuttle(_)
        | Action::StartShuttle(_)
        | Action::StartFromShuttle(_) => action.kind().as_str(),
    }
}

fn describe_action(action: &Action, at: Option<&str>, offset: f64) -> String {
    let (word, time) = match action {
        Action::Stop(stop) if Some(stop.location.as_str()) == at => {
            ("dep", stop.depart.or(stop.arrive))
        }
        _ => (action_word(action), action_time(action)),
    };
    let when = time.map(|time| clock_text(time, offset));
    let parts = [Some(word), action_location(action), when.as_deref()];
    let said: Vec<&str> = parts
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    said.join(" ")
}

fn clock_text(time: SimTime, offset: f64) -> String {
    format_sim_time(time + offset, false)
}

const fn row(time: Option<String>, label: String) -> TrainTimetableRow {
    TrainTimetableRow {
        time,
        label,
        split: None,
    }
}

fn stop_row(stop: &Stop, offset: f64) -> TrainTimetableRow {
    let location = &stop.location;
    let part = |word: &str, time: SimTime| {
        row(Some(clock_text(time, offset)), format!("{word} {location}"))
    };
    match (stop.arrive, stop.depart) {
        (Some(arrive), Some(depart)) => {
            let times = format!(
                "{}–{}",
                clock_text(arrive, offset),
                clock_text(depart, offset)
            );
            TrainTimetableRow {
                time: Some(times),
                label: location.clone(),
                split: (arrive != depart).then(|| {
                    Box::new(TrainTimetableSplit {
                        arrival: part("arr", arrive),
                        departure: part("dep", depart),
                    })
                }),
            }
        }
        (Some(arrive), None) => part("arr", arrive),
        (None, Some(depart)) => part("dep", depart),
        (None, None) => row(None, location.clone()),
    }
}

fn action_row(action: &Action, offset: f64) -> TrainTimetableRow {
    let label = match action {
        Action::Stop(stop) => return stop_row(stop, offset),
        Action::StartNew(_) => "start".to_owned(),
        Action::StartNewService(a) => format!("from {}", a.from_ref),
        Action::StartFromSplit(a) => format!("split from {}", a.from_ref),
        Action::Pass(a) => format!("pass {}", a.location),
        Action::ChangeDirection(_) => "reverse".to_owned(),
        Action::ChangeDescription(a) => format!("rename \"{}\"", a.description),
        Action::ChangeMaxSpeed(a) => {
            format!("max {} km/h", numbers::to_text(a.max_speed_kmh))
        }
        Action::FrontSplit(a) | Action::RearSplit(a) => format!("split → {}", a.new_ref),
        Action::JoinedBy(a) => format!("joined by {}", a.other_ref),
        Action::FinishNewService(a) => format!("→ {}", a.next_ref),
        Action::FinishJoin(a) => format!("join {}", a.other_ref),
        Action::FinishToShuttle(a) => format!("→ shuttle {}", a.next_ref),
        Action::FinishExit(_) => "exit".to_owned(),
        Action::FinishRemainHere(_) => "terminates".to_owned(),
        Action::StartNewShuttle(a) => format!("shuttle ↔ {}", a.other_ref),
        Action::StartShuttle(a) => format!("shuttle from {}", a.from_ref),
        Action::StartFromShuttle(a) => format!("from shuttle {}", a.from_ref),
        Action::FinishShuttleRemainHere(a) => format!("shuttle ↔ {}", a.other_ref),
        Action::FinishShuttleNewService(a) => {
            format!("shuttle ↔ {} → {}", a.other_ref, a.next_ref)
        }
    };
    row(
        action_time(action).map(|time| clock_text(time, offset)),
        label,
    )
}

/// why: formatted once, with the repeat offset already applied, because a working's booked rows do not change.
pub fn working_timetable_rows(
    services: &ServiceIndex,
    service: &ServiceRef,
    repeat: i64,
) -> Vec<TrainTimetableRow> {
    let Some(service) = services.get(service) else {
        return Vec::new();
    };
    let offset = repeat_offset(service, repeat);
    service
        .actions
        .iter()
        .map(|action| action_row(action, offset))
        .collect()
}

pub fn train_timetable_rows(reader: Reader<'_>, train: &Train) -> Vec<TrainTimetableRow> {
    let w = &train.working;
    working_timetable_rows(reader.services, &w.service, w.repeat)
}

/// why: a finished working marks every remaining step done. A live train's
/// current action is next, and anything after it is still to come.
pub const fn timetable_step_state(
    i: usize,
    index: usize,
    working_done: bool,
    status: TrainStatus,
) -> TrainTimetableState {
    let wrecked = matches!(status, TrainStatus::Crashed | TrainStatus::Derailed);
    if i < index || (working_done && matches!(status, TrainStatus::Finished)) {
        TrainTimetableState::Done
    } else if !working_done && !wrecked && i == index {
        TrainTimetableState::Next
    } else {
        TrainTimetableState::Upcoming
    }
}

pub fn timetable_entries(
    rows: &[TrainTimetableRow],
    index: usize,
    working_done: bool,
    status: TrainStatus,
) -> Vec<TrainTimetableEntry> {
    let entry = |(i, row): (usize, &TrainTimetableRow)| TrainTimetableEntry {
        row: row.clone(),
        state: timetable_step_state(i, index, working_done, status),
    };
    rows.iter().enumerate().map(entry).collect()
}

#[cfg(test)]
mod tests;
