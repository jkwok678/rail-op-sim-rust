//! The "Take control of a train" tutorial.
//!
//! why: worked out from the session each time, like the other tutorials. The
//! cells and names here are those of `scenarios/tutorial`.

use rail_core::timetable::Cell;
use rail_sim::types::{RunState, WaitReason};
use rail_sim::view_types::{SimView, TrainView};

use super::LessonCard;
use super::operate::{
    OperateSession, cancel_off_first, has_arrived, key, route_set_through, session_card,
    session_problem,
};
use crate::shortcuts::ShortcutId;

const EAST_LINK: u8 = 5;
const SIGNAL_1: i32 = 4;
const SIGNAL_2: i32 = 12;
const LAST_PLATFORM: i32 = 10;
const STOP_INDEX: usize = 1;

pub const CONTROL_STEPS: usize = 7;

/// why: running past on a route teaches nothing, so the two ways past are told apart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PassedState {
    #[default]
    No,
    ByHand,
    OnRoute,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ControlProgress {
    pub intro_read: bool,
    /// why: it stands only until it is let past, and a later step must not lead back here.
    pub held_at_signal: bool,
    pub passed: PassedState,
    pub handed_back: bool,
    pub train_seen: bool,
}

fn front_of(train: &TrainView) -> i32 {
    train.segs.last().map_or(0, |s| s.gx)
}

/// why: no view means a fresh session, which starts the lesson over but need not be introduced again.
pub fn note_control(
    progress: ControlProgress,
    _before: Option<&SimView>,
    after: Option<&SimView>,
) -> ControlProgress {
    let Some(after) = after else {
        return ControlProgress {
            intro_read: progress.intro_read,
            ..ControlProgress::default()
        };
    };
    let train = after.trains.first();
    let mut next = ControlProgress {
        intro_read: progress.intro_read || after.run != RunState::Prestart,
        train_seen: progress.train_seen || train.is_some(),
        ..progress
    };
    let Some(train) = train else {
        return next;
    };
    if next.passed == PassedState::No && front_of(train) >= SIGNAL_1 {
        next.passed = if train.signaller_control {
            PassedState::ByHand
        } else {
            PassedState::OnRoute
        };
    }
    next.held_at_signal = next.held_at_signal || train.wait == Some(WaitReason::Signal);
    next.handed_back = next.passed == PassedState::ByHand && !train.signaller_control;
    next
}

fn menu(item: &str) -> String {
    format!("Right-click the train and choose {item}.")
}

fn hold_text(session: &OperateSession<'_>, is_mac: bool) -> String {
    if session.view.is_some_and(|v| !v.routes.is_empty()) {
        return format!(
            "Signal 1 must stay red for this one. Turn on Cancel ({}), right-click where the route starts, then turn Cancel off.",
            key(ShortcutId::RouteCancel, is_mac)
        );
    }
    if session.view.is_some_and(|v| v.run == RunState::Prestart) {
        return format!(
            "Do not set a route. Press Faster ({}) once for 2× speed, then press Run ({}).",
            key(ShortcutId::OperateFaster, is_mac),
            key(ShortcutId::OperateRunPause, is_mac)
        );
    }
    "1T01 is coming in at West. It will stop at Signal 1, because the signal is red.".to_owned()
}

fn pass_text(session: &OperateSession<'_>, is_mac: bool) -> String {
    let cancel_first = cancel_off_first(session.cancel_armed, is_mac);
    let controlling = session
        .view
        .and_then(|v| v.trains.first())
        .is_some_and(|t| t.signaller_control);
    if controlling {
        format!(
            "{cancel_first}{} It goes past this one signal only, and does not stop at Elmfield by itself while you drive.",
            menu("Pass Red Signal")
        )
    } else {
        format!("{cancel_first}{}", menu("Take Signaller Control"))
    }
}

fn hand_back_text(session: &OperateSession<'_>, is_mac: bool) -> String {
    let cancel_first = cancel_off_first(session.cancel_armed, is_mac);
    let moving = session
        .view
        .and_then(|v| v.trains.first())
        .is_some_and(|t| t.speed_kmh > 0.0);
    if moving {
        format!(
            "{cancel_first}Now stop the train before it runs past Elmfield. {} Its timetable can only take over once it stands still.",
            menu("Stop")
        )
    } else {
        format!(
            "{cancel_first}{} It then goes on to call at Elmfield by itself.",
            menu("Restore Timetable Control")
        )
    }
}

fn leave_text(session: &OperateSession<'_>, is_mac: bool) -> String {
    let on_its_way = route_set_through(
        session.view,
        Cell {
            gx: SIGNAL_2,
            gy: 0,
        },
        EAST_LINK,
        Cell {
            gx: SIGNAL_2 + 1,
            gy: 0,
        },
    ) || session
        .view
        .is_some_and(|v| v.trains.iter().any(|t| front_of(t) >= SIGNAL_2));
    if on_its_way {
        "The route is set. 1T01 leaves as soon as its time at Elmfield is up.".to_owned()
    } else {
        format!(
            "{}Signal 2 works as normal. Click Signal 2, then the end of the line at East.",
            cancel_off_first(session.cancel_armed, is_mac)
        )
    }
}

fn cannot_finish(progress: &ControlProgress, view: Option<&SimView>) -> bool {
    let Some(view) = view else {
        return false;
    };
    if has_arrived(view) {
        return false;
    }
    if progress.train_seen && view.trains.is_empty() {
        return true;
    }
    view.trains.iter().any(|train| {
        progress.passed == PassedState::OnRoute
            || train.timetable_index > STOP_INDEX
            || front_of(train) > LAST_PLATFORM
    })
}

pub fn control_card(
    progress: &ControlProgress,
    session: &OperateSession<'_>,
    is_mac: bool,
) -> LessonCard {
    let view = session.view;
    let (step, title, step_text) = if !progress.intro_read {
        (
            1,
            "When a timetable is not enough",
            "Trains drive themselves, but sometimes you must step in: a signal fails, or a train breaks down. Imagine Signal 1 is stuck at red. You will take 1T01 past it by hand.".to_owned(),
        )
    } else if !progress.held_at_signal {
        (2, "Let the train stop", hold_text(session, is_mac))
    } else if progress.passed != PassedState::ByHand {
        (3, "Drive past the red signal", pass_text(session, is_mac))
    } else if !progress.handed_back {
        (4, "Give the train back", hand_back_text(session, is_mac))
    } else if !view.is_some_and(has_arrived) {
        (
            5,
            "Watch the train call",
            "1T01 is back on its timetable, and runs on to Elmfield. It is late, but it makes its stop.".to_owned(),
        )
    } else if !(progress.train_seen && view.is_some_and(|v| v.trains.is_empty())) {
        (6, "Let the train leave", leave_text(session, is_mac))
    } else {
        (
            7,
            "That's it",
            "You can now step in when things go wrong. For real trouble, open Disruptions in the panel and turn on delays or failures. A train that breaks down is mended from the same menu: take control, then Repair Failed Train.".to_owned(),
        )
    };
    let missed = if progress.passed == PassedState::OnRoute {
        "1T01 ran past Signal 1 on a route. Press Start again, and leave the signal red this time."
    } else {
        "1T01 has gone past Elmfield or can no longer call there. Press Start again to have another go."
    };
    let wrong = session_problem(session, cannot_finish(progress, view), missed);
    session_card(step, title, step_text, wrong, session)
}
