//! The trains that will need the signaller next.
//!
//! why: RailOS §11, so the list is worth watching when they are off the screen.

use rail_core::numbers;
use rail_sim::types::TrainId;
use rail_sim::view_types::{ActionPlace, Due, SimView, TrainView};

pub const TITLE: &str = "Actions due";
pub const NOTHING_DUE: &str = "Nothing due.";
pub const ROW_TITLE: &str = "Show on the map";
pub const DELAYED_TITLE: &str = "Randomly delayed";

#[derive(Debug, Clone, PartialEq)]
pub struct ActionRow {
    /// The headcode, with "+" for a delayed train.
    pub headcode: String,
    pub due: String,
    pub urgent: bool,
    pub delayed: bool,
    pub place: ActionPlace,
}

pub fn due_label(due: Due) -> String {
    match due {
        Due::Now => "Now".to_owned(),
        Due::Minutes(0.0) => "<1 min".to_owned(),
        Due::Minutes(minutes) => format!("{} min", numbers::to_text(minutes)),
    }
}

pub fn action_rows(view: Option<&SimView>) -> Vec<ActionRow> {
    let actions = view.map_or(&[][..], |view| &view.actions_due);
    actions
        .iter()
        .map(|action| ActionRow {
            headcode: format!(
                "{}{}",
                action.headcode,
                if action.delayed { "+" } else { "" }
            ),
            due: due_label(action.due),
            urgent: action.due == Due::Now,
            delayed: action.delayed,
            place: action.place,
        })
        .collect()
}

/// why: a train's front is its last segment, and that is the cell to centre on.
pub fn train_cell(train: &TrainView) -> Option<(i32, i32)> {
    train.segs.last().map(|seg| (seg.gx, seg.gy))
}

/// The cell for a train in the list of trains or actions.
pub fn train_cell_by_id(view: &SimView, id: TrainId) -> Option<(i32, i32)> {
    view.trains
        .iter()
        .find(|train| train.id == id)
        .and_then(train_cell)
}

/// The cell to centre the map on for an action.
pub fn action_cell(place: ActionPlace, view: &SimView) -> Option<(i32, i32)> {
    match place {
        ActionPlace::Train { train_id } => train_cell_by_id(view, train_id),
        ActionPlace::Exit(cell) => Some((cell.gx, cell.gy)),
    }
}

#[cfg(test)]
mod tests;
