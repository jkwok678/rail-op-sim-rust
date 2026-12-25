//! Short ways to write a timetable. Every cell is on row 0.

use rail_core::timetable::{
    Action, ChangeDirection, FinishExit, FinishJoin, FinishNewService, FinishRemainHere,
    FinishShuttleRemainHere, JoinedBy, Pass, Repeat, Service, Split, StartFromSplit, StartNew,
    StartNewService, StartNewShuttle, Stop,
};

use super::{cell, service, t};

pub(crate) fn start(time: &str, rear: i32, front: i32) -> Action {
    Action::StartNew(StartNew {
        warning: None,
        time: t(time),
        rear: cell(rear, 0),
        front: cell(front, 0),
        signaller_control: None,
    })
}

/// A new train at 06:00 that the signaller has from the first.
pub(crate) fn start_controlled(rear: i32, front: i32) -> Action {
    Action::StartNew(StartNew {
        warning: None,
        time: t("06:00"),
        rear: cell(rear, 0),
        front: cell(front, 0),
        signaller_control: Some(true),
    })
}

pub(crate) fn start_shuttle(rear: i32, front: i32, other: &str) -> Action {
    Action::StartNewShuttle(StartNewShuttle {
        warning: None,
        time: t("06:00"),
        rear: cell(rear, 0),
        front: cell(front, 0),
        other_ref: other.to_owned(),
    })
}

pub(crate) fn start_from_split(time: &str, from: &str) -> Action {
    Action::StartFromSplit(StartFromSplit {
        warning: None,
        time: t(time),
        from_ref: from.to_owned(),
    })
}

pub(crate) fn start_new_service(time: &str, from: &str) -> Action {
    Action::StartNewService(StartNewService {
        warning: None,
        time: t(time),
        from_ref: from.to_owned(),
    })
}

fn stop_at(location: &str, arrive: Option<&str>, depart: Option<&str>) -> Action {
    Action::Stop(Stop {
        warning: None,
        location: location.to_owned(),
        arrive: arrive.map(t),
        depart: depart.map(t),
        min_dwell_seconds: None,
    })
}

pub(crate) fn stop(location: &str, arrive: &str, depart: &str) -> Action {
    stop_at(location, Some(arrive), Some(depart))
}

pub(crate) fn arrive(location: &str, time: &str) -> Action {
    stop_at(location, Some(time), None)
}

pub(crate) fn depart(location: &str, time: &str) -> Action {
    stop_at(location, None, Some(time))
}

pub(crate) fn pass(location: &str, time: &str) -> Action {
    Action::Pass(Pass {
        warning: None,
        time: t(time),
        location: location.to_owned(),
    })
}

pub(crate) fn change_direction(time: &str) -> Action {
    Action::ChangeDirection(ChangeDirection {
        warning: None,
        time: t(time),
    })
}

pub(crate) fn front_split(time: &str, new: &str) -> Action {
    Action::FrontSplit(split(time, new))
}

pub(crate) fn joined_by(time: &str, other: &str) -> Action {
    Action::JoinedBy(JoinedBy {
        warning: None,
        time: t(time),
        other_ref: other.to_owned(),
    })
}

pub(crate) fn finish_join(time: &str, other: &str) -> Action {
    Action::FinishJoin(FinishJoin {
        warning: None,
        time: t(time),
        other_ref: other.to_owned(),
    })
}

pub(crate) fn finish_new_service(time: &str, next: &str) -> Action {
    Action::FinishNewService(FinishNewService {
        warning: None,
        time: t(time),
        next_ref: next.to_owned(),
    })
}

pub(crate) fn finish_shuttle(time: &str, other: &str) -> Action {
    Action::FinishShuttleRemainHere(FinishShuttleRemainHere {
        warning: None,
        time: t(time),
        other_ref: other.to_owned(),
    })
}

pub(crate) fn finish_exit(time: &str, gx: i32) -> Action {
    Action::FinishExit(FinishExit {
        warning: None,
        time: t(time),
        exits: vec![cell(gx, 0)],
    })
}

pub(crate) fn remain_here() -> Action {
    Action::FinishRemainHere(FinishRemainHere { warning: None })
}

/// The same action, announced to the signaller.
pub(crate) fn warned(action: &Action) -> Action {
    let mut fields = serde_json::to_value(action).unwrap();
    fields["warning"] = true.into();
    serde_json::from_value(fields).unwrap()
}

/// A service that takes over the train of another.
pub(crate) fn takeover(reference: &str, actions: Vec<Action>) -> Service {
    Service {
        train: None,
        ..service(reference, actions)
    }
}

/// The same service run again `count` times.
pub(crate) fn repeated(
    service: Service,
    interval_minutes: f64,
    headcode_increment: i64,
    count: i64,
) -> Service {
    let repeat = Some(Repeat {
        interval_minutes,
        headcode_increment,
        count,
    });
    Service { repeat, ..service }
}

/// The same stop, with a least time to stand there.
pub(crate) fn standing(seconds: f64, action: Action) -> Action {
    let Action::Stop(stop) = action else {
        panic!("only a stop has a dwell");
    };
    Action::Stop(Stop {
        min_dwell_seconds: Some(seconds),
        ..stop
    })
}

pub(crate) fn split(time: &str, new_ref: &str) -> Split {
    Split {
        warning: None,
        time: t(time),
        new_ref: new_ref.to_owned(),
        mass_percent: None,
        power_percent: None,
    }
}
