//! The "Run a railway" tutorial, plus helpers shared by the other operate tutorials.
//!
//! why: the step is worked out from the session each time, never counted, so a
//! user who acts early, late or in another order is always shown what is still
//! to do. The cells and names here are those of `scenarios/tutorial`.

use indexmap::IndexSet;

use rail_core::timetable::Cell;
use rail_sim::types::{RunState, TrainStatus};
use rail_sim::view_types::{SimView, ViewSeg};

use super::LessonCard;
use crate::session::SessionStatus;
use crate::shortcuts::ShortcutId;

const SIGNAL_1: i32 = 4;
const SIGNAL_2: i32 = 12;
const EAST_LINK: u8 = 5;
/// why: the train's stop at Elmfield, in the service's list of actions.
const STOP_INDEX: usize = 1;

pub const TUTORIAL_STEPS: usize = 7;

/// why: what a later view no longer shows, so it is noted as it happens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OperateProgress {
    pub intro_read: bool,
    pub passed_signal1: bool,
    pub called: bool,
    pub train_seen: bool,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct OperateSession<'a> {
    pub view: Option<&'a SimView>,
    pub status: SessionStatus,
    pub cancel_armed: bool,
    pub show_summary: bool,
}

fn route_xs(view: &SimView) -> impl Iterator<Item = i32> + '_ {
    view.routes
        .iter()
        .flat_map(|route| route.segs.iter().map(|s| s.gx))
}

fn train_xs(view: &SimView) -> impl Iterator<Item = i32> + '_ {
    view.trains
        .iter()
        .flat_map(|train| train.segs.iter().map(|s| s.gx))
}

/// why: a train frees its route a cell at a time as it runs onto it, so track
/// freed with no train on it was cancelled. The last cell of a route is dropped
/// ahead of the train, so one cell alone proves nothing.
fn cancelled_between(before: &SimView, after: &SimView) -> bool {
    let accounted: IndexSet<i32> = route_xs(after)
        .chain(train_xs(before))
        .chain(train_xs(after))
        .collect();
    route_xs(before)
        .filter(|gx| !accounted.contains(gx))
        .count()
        > 1
}

pub fn has_arrived(view: &SimView) -> bool {
    let c = &view.counters;
    c.on_time_arrivals + c.late_arrivals + c.early_arrivals > 0.0
}

/// why: no view means a fresh session, which starts the lesson over but need not be introduced again.
pub fn note_operate_progress(
    progress: OperateProgress,
    before: Option<&SimView>,
    after: Option<&SimView>,
) -> OperateProgress {
    let Some(after) = after else {
        return OperateProgress {
            intro_read: progress.intro_read,
            ..OperateProgress::default()
        };
    };
    OperateProgress {
        intro_read: progress.intro_read
            || after.run != RunState::Prestart
            || !after.routes.is_empty(),
        passed_signal1: progress.passed_signal1 || train_xs(after).any(|gx| gx >= SIGNAL_1),
        called: has_arrived(after),
        train_seen: progress.train_seen || !after.trains.is_empty(),
        cancelled: progress.cancelled || before.is_some_and(|b| cancelled_between(b, after)),
    }
}

/// why: a route the other way over the signal would not clear it.
pub fn route_set_through(view: Option<&SimView>, at: Cell, exit: u8, to: Cell) -> bool {
    let Some(view) = view else {
        return false;
    };
    view.routes.iter().any(|route| {
        let passes_at = route
            .segs
            .iter()
            .any(|s| s.gx == at.gx && s.gy == at.gy && s.exit == exit);
        let reaches_to = route.segs.iter().any(|s| s.gx == to.gx && s.gy == to.gy);
        passes_at && reaches_to
    })
}

pub fn route_set_east(view: Option<&SimView>, signal: Cell, to: Cell) -> bool {
    route_set_through(view, signal, EAST_LINK, to)
}

fn route_in_set(view: Option<&SimView>) -> bool {
    route_set_east(
        view,
        Cell {
            gx: SIGNAL_1,
            gy: 0,
        },
        Cell {
            gx: SIGNAL_2 - 1,
            gy: 0,
        },
    )
}

fn train_gone(progress: &OperateProgress, view: Option<&SimView>) -> bool {
    progress.train_seen && view.is_some_and(|v| v.trains.is_empty())
}

pub(super) fn key(id: ShortcutId, is_mac: bool) -> String {
    id.shortcut().display(is_mac)
}

/// why: while Cancel is on, a click on a signal cancels instead of setting a route.
pub fn cancel_off_first(cancel_armed: bool, is_mac: bool) -> String {
    if cancel_armed {
        format!(
            "Turn off Cancel ({}) first. ",
            key(ShortcutId::RouteCancel, is_mac)
        )
    } else {
        String::new()
    }
}

fn route_in_text(session: &OperateSession<'_>, is_mac: bool) -> String {
    let in_the_way = session
        .view
        .is_some_and(|v| route_xs(v).any(|gx| (SIGNAL_1..SIGNAL_2).contains(&gx)));
    if in_the_way {
        return format!(
            "That route does not go from Signal 1 to Signal 2. Turn on Cancel ({}), click where the route starts, then turn Cancel off and try again.",
            key(ShortcutId::RouteCancel, is_mac)
        );
    }
    format!(
        "{}Click Signal 1 on the line, then Signal 2. This keeps the track between them for one train and clears Signal 1 to let it in.",
        cancel_off_first(session.cancel_armed, is_mac)
    )
}

fn leave_text(session: &OperateSession<'_>, is_mac: bool) -> String {
    let on_its_way = route_set_east(
        session.view,
        Cell {
            gx: SIGNAL_2,
            gy: 0,
        },
        Cell {
            gx: SIGNAL_2 + 1,
            gy: 0,
        },
    ) || session
        .view
        .is_some_and(|v| train_xs(v).any(|gx| gx >= SIGNAL_2));
    if on_its_way {
        return "The route is set. 1T01 leaves at 08:02, or as soon as it can if it is late, and goes out at East.".to_owned();
    }
    format!(
        "{}Signal 2 is still red. Click Signal 2, then the end of the line at East. Actions due, in the panel, lists each train that will soon stop at a red signal.",
        cancel_off_first(session.cancel_armed, is_mac)
    )
}

fn first_route_start(view: Option<&SimView>) -> Option<&ViewSeg> {
    view?.routes.first()?.segs.first()
}

fn cancel_text(session: &OperateSession<'_>, is_mac: bool) -> String {
    let Some(start) = first_route_start(session.view) else {
        return format!(
            "{}No more trains are coming, so this is safe to try. Set the route from Signal 1 to Signal 2 again.",
            cancel_off_first(session.cancel_armed, is_mac)
        );
    };
    let at = match start.gx {
        SIGNAL_1 => "Signal 1",
        SIGNAL_2 => "Signal 2",
        _ => "the start of the route",
    };
    if session.cancel_armed {
        format!("Now click {at}. The route goes, and the signal turns red.")
    } else {
        format!(
            "Now take a route away: press Cancel ({}), then click {at}.",
            key(ShortcutId::RouteCancel, is_mac)
        )
    }
}

fn train_harmed(view: Option<&SimView>) -> bool {
    view.is_some_and(|v| {
        v.trains.iter().any(|t| {
            matches!(
                t.status,
                TrainStatus::Crashed | TrainStatus::Derailed | TrainStatus::Spad
            )
        })
    })
}

pub fn session_problem<'a>(
    session: &OperateSession<'_>,
    missed_stop: bool,
    missed_message: &'a str,
) -> Option<&'a str> {
    if session.status == SessionStatus::Error {
        return Some("The simulation stopped. Press Start again.");
    }
    if train_harmed(session.view) || missed_stop {
        Some(missed_message)
    } else {
        None
    }
}

pub fn operate_problem<'a>(
    session: &OperateSession<'_>,
    called: bool,
    train_seen: bool,
    stop_index: usize,
    missed_message: &'a str,
) -> Option<&'a str> {
    let gone = train_seen && session.view.is_some_and(|v| v.trains.is_empty());
    let past_stop = session
        .view
        .is_some_and(|v| v.trains.iter().any(|t| t.timetable_index > stop_index));
    let missed_stop = !called && (gone || past_stop);
    session_problem(session, missed_stop, missed_message)
}

pub fn operate_hints(view: Option<&SimView>) -> String {
    let Some(view) = view else {
        return String::new();
    };
    let locked = if view.locked_routes.is_empty() {
        ""
    } else {
        " The track you cancelled stays locked for two minutes. Wait until it is free to set a route over it."
    };
    let paused = if view.run == RunState::Paused {
        " The clock is paused: press Run to go on."
    } else {
        ""
    };
    format!("{locked}{paused}")
}

pub(super) fn session_card(
    step: usize,
    title: &'static str,
    step_text: String,
    wrong: Option<&str>,
    session: &OperateSession<'_>,
) -> LessonCard {
    let stuck = wrong.is_some();
    let started = session.view.is_some_and(|v| v.run != RunState::Prestart);
    let text = match wrong {
        Some(message) => message.to_owned(),
        None => format!("{step_text}{}", operate_hints(session.view)),
    };
    LessonCard {
        step,
        title,
        text,
        stuck,
        can_next: step == 1 && !stuck,
        can_restart: started || stuck,
    }
}

pub fn operate_card(
    progress: &OperateProgress,
    session: &OperateSession<'_>,
    is_mac: bool,
) -> LessonCard {
    let view = session.view;
    let (step, title, step_text) = if !progress.intro_read {
        (
            1,
            "Welcome",
            "You are the signaller. Trains come in at West, call at Elmfield and leave at East. A signal stays red, and trains stop at it, until you set a route from it.".to_owned(),
        )
    } else if !(progress.passed_signal1 || route_in_set(view)) {
        (2, "Set a route", route_in_text(session, is_mac))
    } else if !view.is_some_and(|v| v.run != RunState::Prestart) {
        (
            3,
            "Start the clock",
            format!(
                "In the panel, press Faster (+) twice to run the clock at 4×. Then press Run. The keys are {} and {}.",
                key(ShortcutId::OperateFaster, is_mac),
                key(ShortcutId::OperateRunPause, is_mac)
            ),
        )
    } else if !progress.called {
        (
            4,
            "Watch the train call",
            "1T01 comes in at West, passes Signal 1 and stops at Elmfield. The panel shows what it is doing and what it does next.".to_owned(),
        )
    } else if !train_gone(progress, view) {
        (5, "Let the train leave", leave_text(session, is_mac))
    } else if !progress.cancelled {
        (6, "Cancel a route", cancel_text(session, is_mac))
    } else {
        let cancel_note = if session.cancel_armed {
            format!(
                "Cancel is still on: press {} to turn it off. ",
                key(ShortcutId::RouteCancel, is_mac)
            )
        } else {
            String::new()
        };
        (
            7,
            "That's it",
            format!(
                "You can now set and cancel routes and run trains. {cancel_note}Next, try building a railway of your own."
            ),
        )
    };
    let wrong = operate_problem(
        session,
        progress.called,
        progress.train_seen,
        STOP_INDEX,
        "1T01 can no longer finish its journey as booked. Press Start again to have another go.",
    );
    session_card(step, title, step_text, wrong, session)
}
