//! The "Pass two trains" tutorial.
//!
//! why: worked out from the session each time, like the other tutorials. The
//! cells and names here are those of `scenarios/passing-loop`.

use indexmap::IndexSet;

use rail_core::timetable::Cell;
use rail_sim::types::RunState;
use rail_sim::view_types::{SimView, TrainView};

use super::LessonCard;
use super::operate::{
    OperateSession, cancel_off_first, key, route_set_through, session_card, session_problem,
};
use crate::shortcuts::ShortcutId;

const EAST_LINK: u8 = 5;
const WEST_LINK: u8 = 3;
const WEST_POINTS: i32 = 7;
const EAST_POINTS: i32 = 17;
/// why: both trains call once, as the second action of their service.
const STOP_INDEX: usize = 1;

pub const PASS_STEPS: usize = 8;

/// why: while the clock runs a route takes a few seconds to set, and the engine refuses another until then.
const BEING_SET: &str =
    "The route is being set. Wait a moment: the next one can be set when this one is ready.";

#[derive(Clone, Copy)]
struct Move {
    signal: &'static str,
    at: Cell,
    /// why: the link a route leaves the signal by, so one the other way does not count.
    exit: u8,
    /// why: the last cell before the far end, as a route may stop short of the signal it runs to.
    reaches: Cell,
    end: &'static str,
}

#[derive(Clone, Copy)]
struct Journey {
    headcode: &'static str,
    into: Move,
    out: Move,
    /// why: false reverses comparison so one helper serves both directions.
    eastbound: bool,
}

impl Journey {
    fn along(self, gx: i32) -> i32 {
        if self.eastbound { gx } else { -gx }
    }
}

const EASTBOUND: Journey = Journey {
    headcode: "1T01",
    into: Move {
        signal: "Signal 1",
        at: Cell { gx: 4, gy: 0 },
        exit: EAST_LINK,
        reaches: Cell { gx: 13, gy: 1 },
        end: "Signal 2",
    },
    out: Move {
        signal: "Signal 2",
        at: Cell { gx: 14, gy: 1 },
        exit: EAST_LINK,
        reaches: Cell { gx: 23, gy: 0 },
        end: "the end of the line at East",
    },
    eastbound: true,
};

const WESTBOUND: Journey = Journey {
    headcode: "1T02",
    into: Move {
        signal: "Signal 3",
        at: Cell { gx: 20, gy: 0 },
        exit: WEST_LINK,
        reaches: Cell { gx: 10, gy: 0 },
        end: "Signal 4",
    },
    out: Move {
        signal: "Signal 4",
        at: Cell { gx: 9, gy: 0 },
        exit: WEST_LINK,
        reaches: Cell { gx: 1, gy: 0 },
        end: "the end of the line at West",
    },
    eastbound: false,
};

const JOURNEYS: [Journey; 2] = [EASTBOUND, WESTBOUND];

/// why: signal names, for the ones a train has already run past, whose route is gone by then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PassProgress {
    pub intro_read: bool,
    pub passed: Vec<String>,
    pub seen: Vec<String>,
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|existing| existing == item) {
        list.push(item.to_owned());
    }
}

fn train_of(view: &SimView, journey: Journey) -> Option<&TrainView> {
    view.trains.iter().find(|t| t.headcode == journey.headcode)
}

fn has_passed(journey: Journey, mv: Move, train: &TrainView) -> bool {
    train
        .segs
        .iter()
        .any(|s| journey.along(s.gx) >= journey.along(mv.at.gx))
}

/// why: no view means a fresh session, which starts the lesson over but need not be introduced again.
pub fn note_pass(
    progress: PassProgress,
    _before: Option<&SimView>,
    after: Option<&SimView>,
) -> PassProgress {
    let Some(after) = after else {
        return PassProgress {
            intro_read: progress.intro_read,
            ..PassProgress::default()
        };
    };
    let mut passed = progress.passed;
    let mut seen = progress.seen;
    for journey in JOURNEYS {
        if let Some(train) = train_of(after, journey) {
            for mv in [journey.into, journey.out] {
                if has_passed(journey, mv, train) {
                    push_unique(&mut passed, mv.signal);
                }
            }
        }
    }
    for train in &after.trains {
        push_unique(&mut seen, &train.headcode);
    }
    PassProgress {
        intro_read: progress.intro_read
            || after.run != RunState::Prestart
            || !after.routes.is_empty(),
        passed,
        seen,
    }
}

fn is_ready(mv: Move, progress: &PassProgress, view: Option<&SimView>) -> bool {
    progress.passed.iter().any(|s| s == mv.signal)
        || route_set_through(view, mv.at, mv.exit, mv.reaches)
}

fn arrivals(view: Option<&SimView>) -> f64 {
    view.map_or(0.0, |v| {
        let c = &v.counters;
        c.on_time_arrivals + c.late_arrivals + c.early_arrivals
    })
}

fn both_called(view: Option<&SimView>) -> bool {
    arrivals(view) >= JOURNEYS.len() as f64
}

/// why: a train past its stop, or gone, must have been counted as arriving there.
fn missed_stop(progress: &PassProgress, view: Option<&SimView>) -> bool {
    let Some(view) = view else {
        return false;
    };
    let present: IndexSet<&str> = view.trains.iter().map(|t| t.headcode.as_str()).collect();
    let past = view
        .trains
        .iter()
        .filter(|t| t.timetable_index > STOP_INDEX)
        .count();
    let gone = progress
        .seen
        .iter()
        .filter(|headcode| !present.contains(headcode.as_str()))
        .count();
    (past + gone) as f64 > arrivals(Some(view))
}

fn cancel_advice(is_mac: bool) -> String {
    format!(
        "Turn on Cancel ({}), right-click where the route starts, then turn Cancel off and try again.",
        key(ShortcutId::RouteCancel, is_mac)
    )
}

/// why: until both trains are in the station, a route out of it leads into the other one's path.
fn leads_out(view: Option<&SimView>) -> bool {
    view.is_some_and(|v| {
        v.routes.iter().flat_map(|r| &r.segs).any(|s| {
            (s.gx > EAST_POINTS && s.exit == EAST_LINK)
                || (s.gx < WEST_POINTS && s.exit == WEST_LINK)
        })
    })
}

fn route_in_text(
    journey: Journey,
    aside: &str,
    session: &OperateSession<'_>,
    is_mac: bool,
) -> String {
    if session.view.is_some_and(|v| v.pending_route.is_some()) {
        return BEING_SET.to_owned();
    }
    if leads_out(session.view) {
        return format!(
            "A route leads out of the station, but the other train is coming the other way. {}",
            cancel_advice(is_mac)
        );
    }
    let into = journey.into;
    let starts_here = session.view.is_some_and(|v| {
        v.routes
            .iter()
            .flat_map(|r| &r.segs)
            .any(|s| s.gx == into.at.gx && s.gy == into.at.gy && s.exit == into.exit)
    });
    if starts_here {
        return format!(
            "That route does not go from {} to {}. {}",
            into.signal,
            into.end,
            cancel_advice(is_mac)
        );
    }
    format!(
        "{}Click {}, then {}, to bring {} into Oakley. {aside}",
        cancel_off_first(session.cancel_armed, is_mac),
        into.signal,
        into.end,
        journey.headcode
    )
}

fn send_on_text(progress: &PassProgress, session: &OperateSession<'_>, is_mac: bool) -> String {
    if session.view.is_some_and(|v| v.pending_route.is_some()) {
        return BEING_SET.to_owned();
    }
    let Some(next) = JOURNEYS
        .iter()
        .find(|j| !is_ready(j.out, progress, session.view))
    else {
        return "Both routes are set. The trains leave at 08:03, or as soon as they can if they are late.".to_owned();
    };
    format!(
        "{}Both trains are in, so the single line is free. Click {}, then {}, to let {} go.",
        cancel_off_first(session.cancel_armed, is_mac),
        next.out.signal,
        next.out.end,
        next.headcode
    )
}

pub fn pass_card(
    progress: &PassProgress,
    session: &OperateSession<'_>,
    is_mac: bool,
) -> LessonCard {
    let view = session.view;
    let (step, title, step_text) = if !progress.intro_read {
        (
            1,
            "Two trains, one line",
            "1T01 comes from West and 1T02 from East, on a single line. They can only pass at Oakley, where the line has two tracks. Your job is to bring both in before you let either out.".to_owned(),
        )
    } else if !is_ready(EASTBOUND.into, progress, view) {
        (
            2,
            "Bring in the first train",
            route_in_text(
                EASTBOUND,
                "Watch the points: they move to the upper track by themselves.",
                session,
                is_mac,
            ),
        )
    } else if !is_ready(WESTBOUND.into, progress, view) {
        (
            3,
            "Bring in the second train",
            route_in_text(
                WESTBOUND,
                "It uses the lower track, so the two routes never touch.",
                session,
                is_mac,
            ),
        )
    } else if !view.is_some_and(|v| v.run != RunState::Prestart) {
        (
            4,
            "Start the clock",
            format!(
                "Press Faster ({}) twice for 4× speed, then press Run ({}).",
                key(ShortcutId::OperateFaster, is_mac),
                key(ShortcutId::OperateRunPause, is_mac)
            ),
        )
    } else if !both_called(view) {
        (
            5,
            "Watch them arrive",
            "Both trains are on their way into Oakley. Behind each one the track goes free again, ready for another route.".to_owned(),
        )
    } else if !(!progress.seen.is_empty()
        && both_called(view)
        && view.is_some_and(|v| v.trains.is_empty()))
    {
        (
            6,
            "Send both trains on",
            send_on_text(progress, session, is_mac),
        )
    } else if !session.show_summary {
        (
            7,
            "See how you did",
            "In the panel, press Show next to Performance summary. It gives your score, and how many trains were on time.".to_owned(),
        )
    } else {
        (
            8,
            "That's it",
            "You passed two trains on a single line. Next, learn how to take control of a train when its timetable is not enough.".to_owned(),
        )
    };
    let wrong = session_problem(
        session,
        missed_stop(progress, view),
        "The trains can no longer finish their journeys as booked. Press Start again to have another go.",
    );
    session_card(step, title, step_text, wrong, session)
}
