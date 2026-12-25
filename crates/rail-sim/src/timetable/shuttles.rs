//! One train going on as another service, and shuttles, which do so over and over.

use rail_core::timetable::{Action, repeat_headcode};

use super::commands::{hold_unsupported, remain_here};
use super::places::standing_at;
use super::working::{action_due, actions_of};
use crate::context::RunnerContext;
use crate::log::LineMark;
use crate::reminders::mark_of;
use crate::service_index::ServiceIndex;
use crate::types::{SimState, Train, TrainId, WorkingRef};

/// why: RailOS sets a repeat's `RunningEntry` when a train takes it over, and never clears it, even if the train is later removed.
pub(super) fn mark_taken_over(state: &mut SimState, service: &str, repeat: i64) {
    // why: a session that does not say what was taken over cannot start to.
    let Some(taken) = &mut state.taken_over else {
        return;
    };
    if !taken
        .iter()
        .any(|w| w.service == service && w.repeat == repeat)
    {
        taken.push(WorkingRef {
            service: service.to_owned(),
            repeat,
        });
    }
}

/// What a train becomes.
#[derive(Debug, Clone, PartialEq)]
pub struct NewService<'a> {
    pub service: &'a str,
    /// Where it stands, for the log.
    pub at: &'a str,
    /// `None` logs the usual line.
    pub message: Option<String>,
    /// `None` keeps the repeat it has.
    pub repeat: Option<i64>,
    pub warned: bool,
    /// Whether a reminder on the action being left is given now.
    pub take_reminder: bool,
}

pub fn become_service(ctx: &mut RunnerContext<'_>, id: TrainId, new: NewService<'_>) -> bool {
    let services = ctx.services;
    let Some(next) = services.get(new.service) else {
        let w = &ctx.state.trains[id].working;
        if let Some(current) = actions_of(services, w).get(w.index) {
            hold_unsupported(ctx, id, current.kind());
        }
        return false;
    };
    let now = ctx.state.time;
    let train = &mut ctx.state.trains[id];
    // why: read before the working changes, since the reminder is on the action being left.
    let mark = if new.take_reminder {
        mark_of(train, new.warned, false)
    } else {
        LineMark::None
    };
    let w = &mut train.working;
    let repeat = new.repeat.unwrap_or(w.repeat);
    w.repeat = repeat;
    let headcode = repeat_headcode(next, repeat);
    let old = std::mem::replace(&mut train.headcode, headcode);
    if let Some(description) = next.description.as_ref().filter(|text| !text.is_empty()) {
        train.description.clone_from(description);
    }
    w.service.clone_from(&next.reference);
    // why: clear unfired reminders from the previous working so they cannot fire if a shuttle or repeat returns to this ref.
    train.action_reminders.clear();
    w.index = 1;
    w.last_action_at = now;
    w.release_at = None;
    w.held_reported = false;
    w.done = false;
    let text = new
        .message
        .unwrap_or_else(|| format!("{old} became new service {} at {}", train.headcode, new.at));
    mark_taken_over(ctx.state, &next.reference, repeat);
    ctx.info(text, mark);
    true
}

/// why: the last repeat has none left to go back for.
fn repeats_left(services: &ServiceIndex, service: &str, repeat: i64) -> bool {
    let repeats = services.get(service).and_then(|s| s.repeat);
    repeat < repeats.map_or(0, |r| r.count)
}

/// why: repeats still left return to the alternating service. The last repeat
/// forms the non-repeating service, unless this finish is to stay here.
pub(super) fn run_shuttle_finish(
    ctx: &mut RunnerContext<'_>,
    id: TrainId,
    action: &Action,
) -> bool {
    let (time, other, next) = match action {
        Action::FinishToShuttle(a) => (a.time, None, Some(&a.next_ref)),
        Action::FinishShuttleRemainHere(a) => (a.time, Some(&a.other_ref), None),
        Action::FinishShuttleNewService(a) => (a.time, Some(&a.other_ref), Some(&a.next_ref)),
        _ => return false,
    };
    if !action_due(ctx, id, time) {
        return false;
    }
    let train = &ctx.state.trains[id];
    let at = standing_at(ctx.graph, train);
    let w = &train.working;
    let back = other.filter(|_| repeats_left(ctx.services, &w.service, w.repeat));
    let (service, repeat) = match (back, next) {
        (Some(other), _) => (other, w.repeat + 1),
        (None, Some(next)) => (next, 0),
        (None, None) => {
            remain_here(ctx, id, action.warning());
            return false;
        }
    };
    let new = NewService {
        service,
        at: &at,
        message: None,
        repeat: Some(repeat),
        warned: action.warning(),
        take_reminder: true,
    };
    become_service(ctx, id, new)
}

/// why: a shuttle with repeats left returns to the service it alternates with.
/// Its last repeat forms the non-repeating service, when it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceHandover<'a> {
    pub service: &'a str,
    pub repeat: i64,
    pub action_index: usize,
}

pub fn handover_target<'a>(
    services: &'a ServiceIndex,
    train: &Train,
) -> Option<ServiceHandover<'a>> {
    let w = &train.working;
    for (action_index, action) in actions_of(services, w).iter().enumerate().skip(w.index) {
        let left = || repeats_left(services, &w.service, w.repeat);
        let (service, repeat) = match action {
            Action::FinishNewService(a) => (&a.next_ref, w.repeat),
            Action::FinishToShuttle(a) => (&a.next_ref, 0),
            Action::FinishShuttleRemainHere(a) if left() => (&a.other_ref, w.repeat + 1),
            Action::FinishShuttleRemainHere(_) => return None,
            Action::FinishShuttleNewService(a) if left() => (&a.other_ref, w.repeat + 1),
            Action::FinishShuttleNewService(a) => (&a.next_ref, 0),
            _ => continue,
        };
        return Some(ServiceHandover {
            service,
            repeat,
            action_index,
        });
    }
    None
}
