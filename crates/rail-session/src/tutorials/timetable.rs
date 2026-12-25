//! The "Write a timetable" tutorial.
//!
//! why: like the first two tutorials, the step is derived from the live stores
//! on every change, so editing out of order, choosing different times or going
//! back from Operate to Timetable all land on what is left to do.

use rail_core::timetable::{
    Action, Cell, FinishExit, Service, Severity, StartNew, Stop, Timetable, TimetableIssue,
    format_sim_time,
};
use rail_sim::types::{RunState, TrainStatus};
use rail_sim::view_types::SimView;

use super::LessonCard;
use super::operate::{
    OperateSession, cancel_off_first, has_arrived, key, operate_hints, operate_problem,
    route_set_east,
};
use super::practice_line::PracticeRailway;
use crate::saves::AppMode;
use crate::shortcuts::ShortcutId;

const SUGGESTED_START: f64 = 6.0 * 3600.0;
/// why: a longer gap leaves the user watching an empty map for minutes even at top speed.
const MAX_WAIT_S: f64 = 10.0 * 60.0;

pub const TIMETABLE_STEPS: usize = 9;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimetableRunProgress {
    pub passed_signal1: bool,
    pub passed_signal2: bool,
    pub called: bool,
    pub train_seen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickField {
    Rear,
    Front,
    Exit,
}

#[derive(Debug, Clone, Copy)]
pub struct TimetableSession<'a> {
    pub railway: &'a PracticeRailway,
    pub mode: AppMode,
    pub timetable: &'a Timetable,
    pub issues: &'a [TimetableIssue],
    pub selected_service_ref: Option<&'a str>,
    pub selected_action_index: Option<usize>,
    pub pending_pick_field: Option<PickField>,
    pub operate: OperateSession<'a>,
    pub progress: TimetableRunProgress,
}

fn active_service<'a>(session: &TimetableSession<'a>) -> Option<&'a Service> {
    session
        .selected_service_ref
        .and_then(|wanted| {
            session
                .timetable
                .services
                .iter()
                .find(|s| s.reference == wanted)
        })
        .or_else(|| session.timetable.services.first())
}

fn find_start(service: Option<&Service>) -> Option<(usize, &StartNew)> {
    service?.actions.iter().enumerate().find_map(|(i, a)| {
        if let Action::StartNew(start) = a {
            Some((i, start))
        } else {
            None
        }
    })
}

fn find_stop(service: Option<&Service>) -> Option<(usize, &Stop)> {
    service?.actions.iter().enumerate().find_map(|(i, a)| {
        if let Action::Stop(stop) = a {
            Some((i, stop))
        } else {
            None
        }
    })
}

fn find_exit(service: Option<&Service>) -> Option<(usize, &FinishExit)> {
    service?.actions.iter().enumerate().find_map(|(i, a)| {
        if let Action::FinishExit(exit) = a {
            Some((i, exit))
        } else {
            None
        }
    })
}

fn starts_soon(timetable: &Timetable, start: &StartNew) -> bool {
    let wait = start.time - timetable.start_time;
    (0.0..=MAX_WAIT_S).contains(&wait)
}

fn first_error(issues: &[TimetableIssue]) -> Option<&TimetableIssue> {
    issues.iter().find(|i| i.severity == Severity::Error)
}

pub fn note_timetable_run(
    progress: TimetableRunProgress,
    railway: &PracticeRailway,
    after: Option<&SimView>,
) -> TimetableRunProgress {
    let Some(after) = after.filter(|v| v.run != RunState::Prestart) else {
        return TimetableRunProgress::default();
    };
    let mut passed_signal1 = progress.passed_signal1;
    let mut passed_signal2 = progress.passed_signal2;
    for seg in after
        .trains
        .iter()
        .flat_map(|train| &train.segs)
        .filter(|seg| seg.gy == railway.west_exit.gy)
    {
        if seg.gx >= railway.signal1.gx {
            passed_signal1 = true;
        }
        if seg.gx >= railway.signal2.gx {
            passed_signal2 = true;
        }
    }
    TimetableRunProgress {
        passed_signal1,
        passed_signal2,
        called: progress.called || has_arrived(after),
        train_seen: progress.train_seen || !after.trains.is_empty(),
    }
}

fn start_done(session: &TimetableSession<'_>) -> bool {
    let Some((_, start)) = find_start(active_service(session)) else {
        return false;
    };
    start.rear == session.railway.west_exit
        && start.front == session.railway.next_cell
        && starts_soon(session.timetable, start)
}

fn stop_done(session: &TimetableSession<'_>) -> bool {
    let service = active_service(session);
    let start = find_start(service).map(|(_, s)| s);
    let Some((_, stop)) = find_stop(service) else {
        return false;
    };
    let (Some(arrive), Some(depart)) = (stop.arrive, stop.depart) else {
        return false;
    };
    stop.location == session.railway.station
        && depart > arrive
        && start.is_none_or(|s| arrive >= s.time)
}

fn exit_done(session: &TimetableSession<'_>) -> bool {
    let service = active_service(session);
    let stop = find_stop(service).map(|(_, s)| s);
    let start = find_start(service).map(|(_, s)| s);
    let Some((_, finish)) = find_exit(service) else {
        return false;
    };
    let earliest = stop
        .and_then(|s| s.depart.or(s.arrive))
        .or_else(|| start.map(|s| s.time))
        .unwrap_or(0.0);
    finish.exits.contains(&session.railway.east_exit) && finish.time >= earliest
}

fn route1_ready(session: &TimetableSession<'_>) -> bool {
    session.progress.passed_signal1
        || route_set_east(
            session.operate.view,
            session.railway.signal1,
            Cell {
                gx: session.railway.signal2.gx - 1,
                gy: session.railway.signal2.gy,
            },
        )
}

fn route2_ready(session: &TimetableSession<'_>) -> bool {
    session.progress.passed_signal2
        || route_set_east(
            session.operate.view,
            session.railway.signal2,
            Cell {
                gx: session.railway.signal2.gx + 1,
                gy: session.railway.signal2.gy,
            },
        )
}

fn start_text(session: &TimetableSession<'_>) -> String {
    let service = active_service(session);
    let Some(service) =
        service.filter(|s| session.selected_service_ref == Some(s.reference.as_str()))
    else {
        return "Select your service on the left of the panel.".to_owned();
    };
    let Some((index, start)) = find_start(Some(service)) else {
        return "Open Add an action… and choose Start a new train.".to_owned();
    };
    match session.pending_pick_field {
        Some(PickField::Rear) => {
            return "Click the west exit on the map — the leftmost square of the line.".to_owned();
        }
        Some(PickField::Front) => {
            return "Click the square just to the right of the west exit.".to_owned();
        }
        Some(PickField::Exit) | None => {}
    }
    if start.rear != session.railway.west_exit {
        return if session.selected_action_index == Some(index) {
            format!(
                "Rear is at ({}, {}), not your west exit. Press the crosshair next to Rear and click the west exit on the map.",
                start.rear.gx, start.rear.gy
            )
        } else {
            "Click the Start a new train row to open it, then set Rear to the west exit.".to_owned()
        };
    }
    if start.front != session.railway.next_cell {
        return "Press the crosshair next to Front and click the square just to the right of the west exit.".to_owned();
    }
    format!(
        "Set Time on Start a new train to {} so the train appears within ten minutes of when the day starts.",
        format_sim_time(session.timetable.start_time, false)
    )
}

fn stop_text(session: &TimetableSession<'_>) -> String {
    let service = active_service(session);
    let start = find_start(service).map(|(_, s)| s);
    let Some((_, stop)) = find_stop(service) else {
        return "Open Add an action… and choose Stop at a location.".to_owned();
    };
    let station = &session.railway.station;
    if stop.location != *station {
        return format!("In Stop at a location, choose {station} as the Location.");
    }
    let base = start.map_or(session.timetable.start_time, |s| s.time);
    format!(
        "Set Arrive to {} and Depart to {} so the train calls at {station} and leaves a minute later.",
        format_sim_time(base + 60.0, false),
        format_sim_time(base + 120.0, false)
    )
}

fn exit_text(session: &TimetableSession<'_>) -> String {
    let service = active_service(session);
    let stop = find_stop(service).map(|(_, s)| s);
    let start = find_start(service).map(|(_, s)| s);
    let Some((_, finish)) = find_exit(service) else {
        return "Open Add an action… and choose Leave the map.".to_owned();
    };
    if session.pending_pick_field == Some(PickField::Exit) {
        return "Click the east exit on the map — the rightmost square of the line.".to_owned();
    }
    if finish.exits.is_empty() {
        return "Press Add an exit, then press its crosshair and click the east exit on the map."
            .to_owned();
    }
    if !finish.exits.contains(&session.railway.east_exit) {
        return "Press the crosshair next to Exit 1 and click the east exit on the map — the rightmost square of the line.".to_owned();
    }
    let base = stop
        .and_then(|s| s.depart.or(s.arrive))
        .or_else(|| start.map(|s| s.time))
        .unwrap_or(SUGGESTED_START);
    format!(
        "Set Time on Leave the map to {}.",
        format_sim_time(base + 60.0, false)
    )
}

fn operate_gate_text(issues: &[TimetableIssue], is_mac: bool) -> String {
    if let Some(problem) = first_error(issues) {
        return format!(
            "Fix this problem first: {} Click the message at the bottom of the panel to jump to it.",
            problem.message
        );
    }
    format!(
        "No problems found. Press Operate at the top of the screen (or press {}) to run your timetable.",
        key(ShortcutId::ModeOperate, is_mac)
    )
}

fn run_text(session: &TimetableSession<'_>, is_mac: bool) -> String {
    let station = &session.railway.station;
    if !route1_ready(session) {
        return format!(
            "{}Click the first signal, then the second signal, to set the route into {station}.",
            cancel_off_first(session.operate.cancel_armed, is_mac)
        );
    }
    if !route2_ready(session) {
        return format!(
            "{}Now click the second signal, then the east exit, so the train can leave {station}.",
            cancel_off_first(session.operate.cancel_armed, is_mac)
        );
    }
    format!(
        "Both routes are set. Press Faster ({}) twice for 4× speed, then press Run ({}).",
        key(ShortcutId::OperateFaster, is_mac),
        key(ShortcutId::OperateRunPause, is_mac)
    )
}

fn watch_text(session: &TimetableSession<'_>) -> String {
    let station = &session.railway.station;
    let service = active_service(session);
    if !session.progress.train_seen {
        let start_time = find_start(service).map_or(session.timetable.start_time, |(_, s)| s.time);
        return format!(
            "Your train enters at the west exit at {}.",
            format_sim_time(start_time, false)
        );
    }
    let depart = find_stop(service).and_then(|(_, s)| s.depart);
    let dwelling = session
        .operate
        .view
        .is_some_and(|v| v.trains.iter().any(|t| t.status == TrainStatus::Dwelling));
    if let Some(depart) = depart.filter(|_| dwelling) {
        return format!(
            "Your train is standing at {station}. It leaves at {}, or as soon as it can if it is late.",
            format_sim_time(depart, false)
        );
    }
    if session.progress.called {
        format!("Your train called at {station} and is heading out at the east exit.")
    } else {
        format!(
            "Your train is on its way into {station}. Watch it stop and wait for its departure time."
        )
    }
}

pub fn timetable_card(session: &TimetableSession<'_>, is_mac: bool) -> LessonCard {
    let service = active_service(session);
    let start_step_done = session.timetable.start_time > 0.0
        || find_start(service).is_some_and(|(_, s)| starts_soon(session.timetable, s));
    let operating_started = session
        .operate
        .view
        .is_some_and(|v| v.run != RunState::Prestart);
    let (step, title, step_text) = if !start_step_done {
        (
            1,
            "Set when the day starts",
            "Set Day starts at the top of the panel to 06:00. Leaving it at 00:00 makes a 06:00 train wait six hours to appear.".to_owned(),
        )
    } else if session.timetable.services.is_empty() {
        (
            2,
            "Add a service",
            "Press Add a service at the bottom-left of the panel. The editor gives it a headcode and a default train.".to_owned(),
        )
    } else if !start_done(session) {
        (3, "Start a new train", start_text(session))
    } else if !stop_done(session) {
        (4, "Stop at the station", stop_text(session))
    } else if !exit_done(session) {
        (5, "Leave the map", exit_text(session))
    } else if !(session.mode == AppMode::Operate && first_error(session.issues).is_none()) {
        (6, "Open Operate", operate_gate_text(session.issues, is_mac))
    } else if !(route1_ready(session) && route2_ready(session) && operating_started) {
        (
            7,
            "Set both routes and press Run",
            run_text(session, is_mac),
        )
    } else if !(session.progress.called
        && session.progress.train_seen
        && session.operate.view.is_some_and(|v| v.trains.is_empty()))
    {
        (8, "Watch your train", watch_text(session))
    } else {
        (
            9,
            "That's it",
            "You wrote a timetable and ran your train from start to finish. Next, run two trains that meet on a single line.".to_owned(),
        )
    };
    let in_operate = session.mode == AppMode::Operate;
    let stop_index = find_stop(service).map_or(1, |(idx, _)| idx);
    let wrong = if in_operate {
        operate_problem(
            &session.operate,
            session.progress.called,
            session.progress.train_seen,
            stop_index,
            "Your train can no longer finish its journey as booked. Press Start again to retry the session — your timetable is kept.",
        )
    } else {
        None
    };
    let hints = if in_operate {
        operate_hints(session.operate.view)
    } else {
        String::new()
    };
    let started = in_operate && operating_started;
    let stuck = wrong.is_some();
    let text = match wrong {
        Some(message) => message.to_owned(),
        None => format!("{step_text}{hints}"),
    };
    LessonCard {
        step,
        title,
        text,
        stuck,
        can_next: false,
        can_restart: started || stuck,
    }
}
