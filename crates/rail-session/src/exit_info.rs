//! What the tooltip over an exit says about the next train in.

use rail_core::timetable::format_sim_time;
use rail_sim::types::RunState;
use rail_sim::view_types::{SimView, TrainView};

pub const HEADING: &str = "Next train in";
pub const NONE_DUE: &str = "No more trains due";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextTrain {
    pub headcode: String,
    pub description: Option<String>,
    pub status_label: String,
}

impl NextTrain {
    pub fn title(&self) -> String {
        match &self.description {
            Some(description) => format!("{} · {description}", self.headcode),
            None => self.headcode.clone(),
        }
    }
}

/// why: a train held outside the exit has entered the timetable already, so it comes before any run still due.
fn train_waiting_outside(view: &SimView, gx: i32, gy: i32) -> Option<&TrainView> {
    view.trains.iter().find(|train| {
        !train.segs.is_empty()
            && train.segs.iter().all(|seg| seg.to <= seg.from)
            && train.segs.iter().any(|seg| seg.gx == gx && seg.gy == gy)
    })
}

/// The next train in at the exit, or `None` when no more are due.
pub fn next_train_in(view: &SimView, gx: i32, gy: i32) -> Option<NextTrain> {
    let next = |headcode: &str, description: &str, status_label| NextTrain {
        headcode: headcode.to_owned(),
        description: (!description.is_empty()).then(|| description.to_owned()),
        status_label,
    };
    if let Some(train) = train_waiting_outside(view, gx, gy) {
        return Some(next(
            &train.headcode,
            &train.description,
            "Waiting to enter".to_owned(),
        ));
    }
    let arrival = view.arrivals.iter().find(|a| a.gx == gx && a.gy == gy)?;
    let due = format!("Due {}", format_sim_time(arrival.due, false));
    // why: the engine only leaves a due run pending while something occupies its way in.
    let status = if view.run != RunState::Prestart && arrival.due <= view.time {
        format!("{due} · entry occupied")
    } else {
        due
    };
    Some(next(&arrival.headcode, &arrival.description, status))
}

#[cfg(test)]
mod tests;
