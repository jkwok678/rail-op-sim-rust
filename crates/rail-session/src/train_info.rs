//! What the tooltip over a train says.

use rail_sim::timetable::timetable_entries;
use rail_sim::types::{TrainStatus, TrainTimetableEntry, TrainTimetableRow};
use rail_sim::view_types::TrainView;

use crate::operate_text::{is_wrecked, train_status_label};
use crate::performance_summary::format_whole_minutes;

pub const SIGNALLER_CONTROL_LINE: &str = "Signaller control";

#[derive(Debug, Clone, PartialEq)]
pub struct HoveredTrainInfo {
    pub headcode: String,
    pub description: Option<String>,
    pub status_label: Option<String>,
    pub next: Option<String>,
    pub signaller_control: bool,
    pub reminder: Option<String>,
    pub random_delay_mins: Option<f64>,
    pub timetable: Option<Vec<TrainTimetableEntry>>,
}

#[derive(Debug, Clone, Copy)]
pub struct TrainInfoOptions<'a> {
    pub timetable_rows: &'a [TrainTimetableRow],
    pub show_basic: bool,
    pub show_timetable: bool,
}

/// why: a segment with `from == to` has no span yet (waiting outside an exit) and is skipped, matching the train layer.
pub fn find_train_at(trains: &[TrainView], gx: i32, gy: i32) -> Option<&TrainView> {
    trains.iter().find(|train| {
        train
            .segs
            .iter()
            .any(|seg| seg.gx == gx && seg.gy == gy && seg.to > seg.from)
    })
}

pub fn hovered_train_info(train: &TrainView, options: TrainInfoOptions<'_>) -> HoveredTrainInfo {
    let basic = options.show_basic;
    let filled = |text: &str| (basic && !text.is_empty()).then(|| text.to_owned());
    // why: once finished, crashed or derailed, `train.next` repeats that status, which the status label already states.
    let redundant_next = is_wrecked(train.status) || train.status == TrainStatus::Finished;
    HoveredTrainInfo {
        headcode: train.headcode.clone(),
        description: filled(&train.description),
        status_label: basic.then(|| train_status_label(train)),
        next: filled(&train.next).filter(|_| !redundant_next),
        signaller_control: basic && train.signaller_control,
        reminder: train.reminder.clone().filter(|_| basic),
        random_delay_mins: train.random_delay_mins.filter(|_| basic),
        timetable: options.show_timetable.then(|| {
            timetable_entries(
                options.timetable_rows,
                train.timetable_index,
                train.working_done,
                train.status,
            )
        }),
    }
}

fn joined(first: &str, second: Option<&str>) -> String {
    match second {
        Some(second) if !second.is_empty() => format!("{first} · {second}"),
        _ => first.to_owned(),
    }
}

impl HoveredTrainInfo {
    pub fn title(&self) -> String {
        joined(&self.headcode, self.description.as_deref())
    }

    pub fn status_line(&self) -> Option<String> {
        let status = self.status_label.as_deref()?;
        Some(joined(status, self.next.as_deref()))
    }

    pub fn random_delay_line(&self) -> Option<String> {
        self.random_delay_mins
            .map(|mins| format!("Total random delay {}", format_whole_minutes(mins)))
    }

    pub fn note_line(&self) -> Option<String> {
        self.reminder
            .as_deref()
            .filter(|note| !note.is_empty())
            .map(|note| format!("Note: {note}"))
    }
}

#[cfg(test)]
mod tests;
