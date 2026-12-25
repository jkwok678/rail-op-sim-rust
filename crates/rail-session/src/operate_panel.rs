//! What the operate panel shows: the clock, the route controls and the trains.

use rail_core::timetable::format_sim_time;
use rail_sim::types::{RouteKind, RunState, TrainId};
use rail_sim::view_types::{SimView, TrainView};

use crate::operate_text::{needs_attention, speed_label, train_status_label};
use crate::session::SessionStatus;

pub const PANEL_LABEL: &str = "Operate panel";
pub const SHOW: &str = "Show";
pub const HIDE: &str = "Hide";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockControls {
    pub time: String,
    pub speed: String,
    /// "Run" or "Pause".
    pub run_label: &'static str,
    pub running: bool,
    /// Whether the buttons work.
    pub enabled: bool,
}

/// Whether there is a view to act on.
pub fn controls_live(view: Option<&SimView>, status: SessionStatus) -> bool {
    view.is_some() && status != SessionStatus::Error
}

pub fn clock_controls(view: Option<&SimView>, status: SessionStatus) -> ClockControls {
    let running = view.is_some_and(|view| view.run == RunState::Running);
    ClockControls {
        time: view.map_or_else(
            || "--:--:--".to_owned(),
            |view| format_sim_time(view.time, true),
        ),
        speed: speed_label(view.map_or(1.0, |view| view.speed)),
        run_label: if running { "Pause" } else { "Run" },
        running,
        enabled: controls_live(view, status),
    }
}

pub const JUMP_TITLE: &str = "Move clock on";
pub const JUMP_RESET: &str = "Reset";
pub const JUMP_SET: &str = "Set clock";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jump {
    pub minutes: u32,
    pub label: &'static str,
    pub name: &'static str,
}

pub const JUMPS: [Jump; 3] = [
    Jump {
        minutes: 1,
        label: "+1m",
        name: "Move the clock on 1 minute",
    },
    Jump {
        minutes: 10,
        label: "+10m",
        name: "Move the clock on 10 minutes",
    },
    Jump {
        minutes: 60,
        label: "+1h",
        name: "Move the clock on 1 hour",
    },
];

/// why: RailOS lets the clock be moved on only before the start or while paused. Running again drops a jump that was not applied.
pub fn jump_shown(view: Option<&SimView>, status: SessionStatus) -> bool {
    status != SessionStatus::Error
        && view.is_some_and(|view| matches!(view.run, RunState::Prestart | RunState::Paused))
}

/// The time a jump built up so far would give, or `None` before any.
pub fn jump_preview(view: Option<&SimView>, minutes: u32) -> Option<String> {
    let time = view.map_or(0.0, |view| view.time);
    (minutes > 0).then(|| {
        format!(
            "New time {}",
            format_sim_time(time + f64::from(minutes) * 60.0, true)
        )
    })
}

/// why: the swatches use the colours RailOS draws for each route kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Sky,
    Emerald,
    Red,
    Fuchsia,
}

pub const ROUTE_KINDS: [(RouteKind, &str, Swatch); 3] = [
    (RouteKind::Auto, "Automatic", Swatch::Sky),
    (RouteKind::Preferred, "Preferred", Swatch::Emerald),
    (RouteKind::Unrestricted, "Unrestricted", Swatch::Red),
];
pub const ROUTE_KIND_GROUP: &str = "Route kind";
pub const CANCEL_ROUTES: &str = "Cancel";
pub const SET_ALL: &str = "Set all automatic";
pub const SET_ALL_TITLE: &str = "Set an automatic route on every plain section between signals";
pub const CALLING_ON: &str = "Calling-on";
pub const CALLING_ON_TITLE: &str =
    "Call a train standing at red onto an occupied platform (Shift+O)";

#[derive(Debug, Clone, Copy)]
pub struct RouteState {
    pub route_kind: RouteKind,
    pub cancel_armed: bool,
    pub call_on_armed: bool,
    pub route_started: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteControls {
    /// The kind shown as chosen, none while cancelling or calling on.
    pub active_kind: Option<RouteKind>,
    /// The kinds and Cancel.
    pub kinds_enabled: bool,
    pub cancel_pressed: bool,
    pub set_all_enabled: bool,
    pub call_on_pressed: bool,
    pub call_on_enabled: bool,
    pub hint: &'static str,
}

pub fn can_call_on(view: Option<&SimView>) -> bool {
    view.is_some_and(|view| view.trains.iter().any(|t| t.calling_on_allowed))
}

fn route_hint(state: RouteState) -> &'static str {
    if state.call_on_armed {
        "Click the stop signal to call the waiting train on."
    } else if state.cancel_armed {
        "Right-click a route's start to cancel it, or a signal on it to cut it there."
    } else if state.route_started {
        "Click a signal, buffers or exit to end the route, or track to route it through — right-click to abandon."
    } else {
        "Click a signal to start a route; click points to change them, or a level crossing to lower or raise it."
    }
}

pub fn route_controls(
    view: Option<&SimView>,
    status: SessionStatus,
    state: RouteState,
) -> RouteControls {
    let errored = status == SessionStatus::Error;
    let can_act = !errored && view.is_some_and(|view| view.run != RunState::Paused);
    RouteControls {
        active_kind: (!state.cancel_armed && !state.call_on_armed).then_some(state.route_kind),
        kinds_enabled: !errored,
        cancel_pressed: state.cancel_armed,
        set_all_enabled: can_act,
        call_on_pressed: state.call_on_armed,
        call_on_enabled: can_act && can_call_on(view),
        hint: route_hint(state),
    }
}

pub const ERROR_TITLE: &str = "The simulation stopped";
pub const RESTART: &str = "Restart session";
pub const STARTING: &str = "Starting the simulation…";
pub const TRAIN_COLUMNS: [&str; 3] = ["Train", "Status", "Next"];
pub const SIGNALLER_BADGE: &str = "SC";
pub const SIGNALLER_BADGE_TITLE: &str = "Signaller control";
pub const NOTE_BADGE: &str = "Note";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrainRow {
    pub id: TrainId,
    pub headcode: String,
    pub signaller_control: bool,
    /// The note badge's tooltip, when there is a note.
    pub note: Option<String>,
    pub status: String,
    /// Draws the status highlighted.
    pub attention: bool,
    pub next: String,
    /// The row's tooltip.
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrainList {
    /// The session stopped, with what went wrong.
    Error(String),
    Starting,
    Empty(&'static str),
    /// How many trains there are: `train_row` words each, as it comes into view.
    Rows(usize),
}

pub fn train_row(train: &TrainView) -> TrainRow {
    let reminder = train.reminder.as_deref().filter(|r| !r.is_empty());
    let title: Vec<&str> = [Some(train.description.as_str()), reminder]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    TrainRow {
        id: train.id,
        headcode: train.headcode.clone(),
        signaller_control: train.signaller_control,
        note: reminder.map(|note| format!("Note: {note}")),
        status: train_status_label(train),
        attention: needs_attention(train),
        next: train.next.clone(),
        title: (!title.is_empty()).then(|| title.join(" · ")),
    }
}

pub fn train_list(view: Option<&SimView>, status: SessionStatus, error: Option<&str>) -> TrainList {
    match status {
        SessionStatus::Error => TrainList::Error(error.unwrap_or_default().to_owned()),
        SessionStatus::Idle | SessionStatus::Loading => TrainList::Starting,
        SessionStatus::Ready => {
            let trains = view.map_or(&[][..], |view| &view.trains);
            if !trains.is_empty() {
                TrainList::Rows(trains.len())
            } else if view.is_some_and(|view| view.run == RunState::Prestart) {
                TrainList::Empty(
                    "The clock has not started. Press Run to start it — trains enter at their booked times.",
                )
            } else {
                TrainList::Empty("No trains on the railway yet.")
            }
        }
    }
}

#[cfg(test)]
mod tests;
