//! Reading the service a train is working.

use rail_core::timetable::{Action, Service, Stop, headcode_of, repeat_headcode, repeat_offset};

use crate::context::{Reader, RunnerContext};
use crate::log::LineMark;
use crate::service_index::ServiceIndex;
use crate::types::{Train, TrainControl, TrainId, TrainWorking};

/// why: RailOS refuses a second timetabled action within 30 seconds of the last.
pub(super) const MIN_ACTION_GAP: f64 = 30.0;

pub fn actions_of<'a>(services: &'a ServiceIndex, w: &TrainWorking) -> &'a [Action] {
    services.get(&w.service).map_or(&[], |s| &s.actions)
}

pub(super) fn offset_of(services: &ServiceIndex, w: &TrainWorking) -> f64 {
    services
        .get(&w.service)
        .map_or(0.0, |s| repeat_offset(s, w.repeat))
}

pub const fn is_command(action: &Action) -> bool {
    !matches!(
        action,
        Action::Stop(_) | Action::Pass(_) | Action::FinishExit(_)
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NextStop<'a> {
    pub stop: &'a Stop,
    pub index: usize,
}

/// why: `None` when something else is booked before the next stop.
pub fn next_stop(actions: &[Action], from: usize) -> Option<NextStop<'_>> {
    for (index, action) in actions.iter().enumerate().skip(from) {
        if let Action::Stop(stop) = action {
            return Some(NextStop { stop, index });
        }
        if is_command(action) {
            return None;
        }
    }
    None
}

pub fn stop_target<'a>(ctx: &RunnerContext<'a>, train: &Train) -> Option<&'a str> {
    let w = &train.working;
    if w.done || matches!(train.control, TrainControl::Signaller { .. }) {
        return None;
    }
    let services = ctx.services;
    next_stop(actions_of(services, w), w.index).map(|next| next.stop.location.as_str())
}

pub fn has_arrived(reader: Reader<'_>, train: &Train) -> bool {
    let w = &train.working;
    match actions_of(reader.services, w).get(w.index) {
        Some(Action::Stop(stop)) => !w.done && Some(&stop.location) == w.at.as_ref(),
        _ => false,
    }
}

pub(super) fn action_due(ctx: &RunnerContext<'_>, train: TrainId, time: f64) -> bool {
    let w = &ctx.state.trains[train].working;
    ctx.state.time >= time + offset_of(ctx.services, w)
        && ctx.state.time >= w.last_action_at + MIN_ACTION_GAP
}

/// why: RailOS takes the headcode increment from the train that is acting, not from the service it names.
pub(super) fn linked_headcode(ctx: &RunnerContext<'_>, train: TrainId, service: &str) -> String {
    let Some(named) = ctx.services.get(service) else {
        return headcode_of(service).to_owned();
    };
    let w = &ctx.state.trains[train].working;
    let own = ctx.services.get(&w.service);
    let numbered = Service {
        reference: named.reference.clone(),
        description: None,
        train: None,
        actions: Vec::new(),
        repeat: own.and_then(|s| s.repeat).or(named.repeat),
    };
    repeat_headcode(&numbered, w.repeat)
}

/// why: a hold is logged once per action, not on every tick it stays held. True the first time.
pub(super) fn first_report(ctx: &mut RunnerContext<'_>, train: TrainId) -> bool {
    !std::mem::replace(&mut ctx.state.trains[train].working.held_reported, true)
}

pub(super) const fn warning_mark(warned: bool) -> LineMark {
    if warned {
        LineMark::Warning
    } else {
        LineMark::None
    }
}
