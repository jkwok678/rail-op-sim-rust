//! Moving a train on in its timetable, or into its next service early.

use rail_core::timetable::{Action, Service, action_location, is_finish_action, repeat_headcode};

use super::{Outcome, Refusal, actions_between, controllable, front_location, refuse};
use crate::context::RunnerContext;
use crate::log::LineMark;
use crate::service_index::ServiceIndex;
use crate::timetable::{
    NewService, ServiceHandover, actions_of, become_service, handover_target, is_command, reverse,
};
use crate::trains::is_wrecked;
use crate::types::{CommandResult, Train, TrainControl, TrainId, TrainStatus, TrainWorking};

/// why: RailOS counts a skipped event unless it is a pass, a departure, a
/// finish, or a change of direction, description or top speed.
fn is_significant(action: &Action) -> bool {
    match action {
        Action::Stop(stop) => stop.arrive.is_some(),
        Action::StartNew(_)
        | Action::StartFromSplit(_)
        | Action::StartNewService(_)
        | Action::StartNewShuttle(_)
        | Action::StartShuttle(_)
        | Action::StartFromShuttle(_)
        | Action::FrontSplit(_)
        | Action::RearSplit(_)
        | Action::JoinedBy(_) => true,
        Action::Pass(_)
        | Action::ChangeDirection(_)
        | Action::ChangeDescription(_)
        | Action::ChangeMaxSpeed(_)
        | Action::FinishNewService(_)
        | Action::FinishJoin(_)
        | Action::FinishToShuttle(_)
        | Action::FinishRemainHere(_)
        | Action::FinishExit(_)
        | Action::FinishShuttleRemainHere(_)
        | Action::FinishShuttleNewService(_) => false,
    }
}

fn count_where(actions: &[Action], counts: impl Fn(&Action) -> bool) -> usize {
    actions.iter().filter(|action| counts(action)).count()
}

fn count_significant(actions: &[Action]) -> f64 {
    count_where(actions, is_significant) as f64
}

fn count_reversals(actions: &[Action]) -> usize {
    count_where(actions, |a| matches!(a, Action::ChangeDirection(_)))
}

#[derive(Debug, Clone, PartialEq)]
pub struct FollowOnCandidate<'a> {
    /// why: the headcode the repeat will actually carry, after the increment.
    pub next_ref: String,
    pub service: &'a Service,
    pub repeat: i64,
    /// why: where in the current service the hand-over is booked.
    pub finish_index: usize,
    /// why: where the follow-on first calls or passes at the train's stop.
    pub match_index: usize,
    /// why: the action in the follow-on the train resumes at, skipping the start it is already past.
    pub resume_index: usize,
}

/// why: `None` unless the train is standing at the stop where the follow-on is
/// booked, so it can become that service early.
pub fn available_follow_on_service<'a>(
    services: &'a ServiceIndex,
    train: &Train,
) -> Option<FollowOnCandidate<'a>> {
    if is_wrecked(train)
        || train.control != TrainControl::Timetable
        || train.working.done
        || train.speed > 0.0
    {
        return None;
    }
    let here = train.working.at.as_deref()?;
    let target = handover_target(services, train)?;
    let next = services.get(target.service)?;

    let mut later = next.actions.iter().enumerate().skip(1);
    let (match_index, matched) = later.find(|(_, a)| action_location(a) == Some(here))?;
    let goes_on = match matched {
        Action::Stop(stop) => stop.depart.is_none(),
        _ => true,
    };
    Some(FollowOnCandidate {
        next_ref: repeat_headcode(next, target.repeat),
        service: next,
        finish_index: target.action_index,
        match_index,
        resume_index: match_index + usize::from(goes_on),
        repeat: target.repeat,
    })
}

/// why: a command carries no location of its own. It is worked at the last stop booked before it.
fn command_place<'a>(
    actions: &'a [Action],
    working: &'a TrainWorking,
    index: usize,
) -> Option<&'a str> {
    let mut before = actions_between(actions, working.index, index).iter().rev();
    let last_stop = before.find_map(|a| match a {
        Action::Stop(stop) => Some(stop.location.as_str()),
        _ => None,
    });
    last_stop.or(working.at.as_deref())
}

/// why: the refusals are kept apart from the skip, so nothing about the train changes until all of them pass.
fn check_skip_target<'a>(
    actions: &'a [Action],
    train: &Train,
    to_index: i64,
) -> Result<(usize, &'a Action), Refusal> {
    let working = &train.working;
    let found = usize::try_from(to_index)
        .ok()
        .filter(|&to| to > working.index)
        .and_then(|to| Some((to, actions.get(to)?)));
    let Some((to, target)) = found else {
        return refuse("Invalid timetable step to skip to.");
    };
    if is_finish_action(target) {
        return refuse("Cannot skip directly to a finish action.");
    }
    if !is_command(target) {
        return Ok((to, target));
    }
    let place = command_place(actions, working, to);
    // why: only a dwelling train works commands, so one sent on its way would never get to this one.
    if train.status != TrainStatus::Dwelling || place != working.at.as_deref() {
        return refuse(format!(
            "That action happens at {}, and the train is not standing there.",
            place.unwrap_or("a booked stop")
        ));
    }
    Ok((to, target))
}

pub(super) fn skip_actions(ctx: &mut RunnerContext<'_>, id: TrainId, to_index: i64) -> Outcome {
    let services = ctx.services;
    let train = controllable(ctx.state, id, "skip timetabled actions")?;
    if train.control != TrainControl::Timetable {
        return refuse("Restore timetable control before skipping timetabled actions.");
    }
    if train.speed > 0.0 {
        return refuse("Train must be stopped before skipping timetabled actions.");
    }
    if train.working.done {
        return refuse("Train has already finished its timetable.");
    }
    let actions = actions_of(services, &train.working);
    let (to_index, target) = check_skip_target(actions, train, to_index)?;

    // why: RailOS leaves out the stop the train is already standing at, since its arrival is done.
    let arrived = train.status == TrainStatus::Dwelling
        && matches!(
            actions.get(train.working.index),
            Some(Action::Stop(stop))
                if stop.depart.is_some() && Some(&stop.location) == train.working.at.as_ref()
        );
    let from = train.working.index + usize::from(arrived);
    let skipped = count_significant(actions_between(actions, from, to_index));

    train.working.index = to_index;
    train.working.done = false;
    train.working.held_reported = false;
    train.working.release_at = None;

    let here = front_location(ctx.graph, train);
    let stays_at_stop = matches!(
        target,
        Action::Stop(stop)
            if here == Some(&stop.location) && train.working.at.as_deref() == here
    );
    if !stays_at_stop && !is_command(target) {
        train.working.at = None;
        train.working.arrived_at = None;
        if train.status == TrainStatus::Dwelling {
            train.status = TrainStatus::Waiting;
            train.wait = None;
        }
    }

    let line = format!("{} skipped timetabled actions", train.headcode);
    ctx.state.counters.skipped_events += skipped;
    ctx.info(line, LineMark::None);
    Ok(CommandResult::done())
}

struct ReadyToBecome<'a> {
    here: String,
    target: ServiceHandover<'a>,
    candidate: FollowOnCandidate<'a>,
}

fn check_become_new_service_preconditions<'a>(
    services: &'a ServiceIndex,
    train: &Train,
) -> Result<ReadyToBecome<'a>, Refusal> {
    if train.control != TrainControl::Timetable {
        return refuse("Restore timetable control before becoming the follow-on service.");
    }
    let here = match &train.working.at {
        Some(at) if train.speed <= 0.0 => at,
        _ => {
            return refuse("Train must be stopped at a location to become the follow-on service.");
        }
    };
    if train.working.done {
        return refuse("Train has already finished its timetable.");
    }
    let Some(target) = handover_target(services, train) else {
        return refuse("This service has no follow-on service.");
    };
    let Some(candidate) = available_follow_on_service(services, train) else {
        return refuse(format!(
            "Follow-on service {} does not call at {here}.",
            target.service
        ));
    };
    Ok(ReadyToBecome {
        here: here.clone(),
        target,
        candidate,
    })
}

pub(super) fn become_new_service(ctx: &mut RunnerContext<'_>, id: TrainId) -> Outcome {
    let services = ctx.services;
    let train = &*controllable(ctx.state, id, "become a new service")?;
    let ReadyToBecome {
        here,
        target,
        candidate,
    } = check_become_new_service_preconditions(services, train)?;

    let passed_here = actions_between(
        actions_of(services, &train.working),
        train.working.index,
        candidate.finish_index,
    );
    let next = candidate.service;
    let passed_next = |to| actions_between(&next.actions, 1, to);
    // why: RailOS counts what is passed over in this service, then what is passed over in the follow-on before it reaches this stop.
    let skipped =
        count_significant(passed_here) + count_significant(passed_next(candidate.match_index));
    let skipped_reversals =
        count_reversals(passed_here) + count_reversals(passed_next(candidate.resume_index));
    let message = format!(
        "{} became follow-on service {} early at {here}",
        train.headcode, candidate.next_ref
    );

    ctx.state.counters.skipped_events += skipped;
    let changed = become_service(
        ctx,
        id,
        NewService {
            service: &next.reference,
            at: &here,
            message: Some(message),
            repeat: Some(candidate.repeat),
            warned: false,
            take_reminder: false,
        },
    );
    if !changed {
        return refuse(format!("Follow-on service {} not found.", target.service));
    }

    if !skipped_reversals.is_multiple_of(2) {
        reverse(ctx, id);
    }

    let now = ctx.state.time;
    let train = &mut ctx.state.trains[id];
    train.working.index = candidate.resume_index;
    train.working.at = Some(here);
    train.working.arrived_at = Some(now);
    train.working.release_at = None;
    train.status = TrainStatus::Dwelling;
    train.wait = None;
    Ok(CommandResult::done())
}
