//! Two trains becoming one.

use rail_core::js;
use rail_core::timetable::{Action, FinishJoin, JoinedBy};

use super::places::{flip, standing_at};
use super::working::{MIN_ACTION_GAP, action_due, actions_of, first_report, linked_headcode};
use crate::calling_on::clear_calling_on_signal;
use crate::context::RunnerContext;
use crate::messages::{Announcement, announce};
use crate::occupancy::next_seg;
use crate::reminders::mark_of;
use crate::trains::has_power;
use crate::types::{LogLevel, RunStatus, Train, TrainControl, TrainId, TrainStatus};

/// The two ends of a join, by the action each train is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JoinEnd {
    JoinedBy,
    FinishJoin,
}

fn join_end(action: &Action) -> Option<(JoinEnd, &str)> {
    match action {
        Action::JoinedBy(join) => Some((JoinEnd::JoinedBy, &join.other_ref)),
        Action::FinishJoin(join) => Some((JoinEnd::FinishJoin, &join.other_ref)),
        _ => None,
    }
}

/// why: the partner must be the same repeat and stopped on the matching
/// action, or the two ends are not this couple.
fn join_partner<'s>(
    ctx: &'s RunnerContext<'_>,
    train: &Train,
    other_ref: &str,
    expect: JoinEnd,
) -> Option<&'s Train> {
    ctx.state.trains.iter().find(|other| {
        let w = &other.working;
        if other.id == train.id || w.done || other.speed > 0.0 {
            return false;
        }
        if other.control != TrainControl::Timetable
            || w.service != other_ref
            || w.repeat != train.working.repeat
        {
            return false;
        }
        let action = actions_of(ctx.services, w).get(w.index);
        action.and_then(join_end) == Some((expect, &train.working.service))
    })
}

fn trains_adjacent(ctx: &RunnerContext<'_>, a: &Train, b: &Train) -> bool {
    let touches = |from: &Train, to: &Train| {
        let (Some(&rear), Some(&front)) = (from.segs.first(), from.segs.last()) else {
            return false;
        };
        let beside = [front, flip(rear)].map(|seg| next_seg(ctx.graph, &ctx.state.lies, seg));
        to.segs
            .iter()
            .any(|seg| beside.iter().flatten().any(|cell| cell.node == seg.node))
    };
    touches(a, b) || touches(b, a)
}

/// The partner at the other end, when it stands against the train.
fn ready_partner<'s>(
    ctx: &'s RunnerContext<'_>,
    train: &Train,
    other_ref: &str,
    expect: JoinEnd,
) -> Option<&'s Train> {
    join_partner(ctx, train, other_ref, expect)
        .filter(|partner| trains_adjacent(ctx, train, partner))
}

/// why: a stop forced by the train ahead still counts as arriving for the join.
/// The platform end is not the only place the couple can form.
pub(super) fn dwell_for_join(ctx: &mut RunnerContext<'_>, id: TrainId) {
    let train = &ctx.state.trains[id];
    let w = &train.working;
    if train.status == TrainStatus::Dwelling || train.speed > 0.0 {
        return;
    }
    if train.control != TrainControl::Timetable || w.done {
        return;
    }
    let action = actions_of(ctx.services, w).get(w.index);
    let Some((end, other_ref)) = action.and_then(join_end) else {
        return;
    };
    let expect = match end {
        JoinEnd::JoinedBy => JoinEnd::FinishJoin,
        JoinEnd::FinishJoin => JoinEnd::JoinedBy,
    };
    let Some(partner) = ready_partner(ctx, train, other_ref, expect) else {
        return;
    };
    let at = [&w.at, &partner.working.at].into_iter().flatten().next();
    let at = match at {
        Some(at) => at.clone(),
        None => standing_at(ctx.graph, train),
    };
    let now = ctx.state.time;
    let train = &mut ctx.state.trains[id];
    train.status = TrainStatus::Dwelling;
    train.wait = None;
    train.working.at = Some(at);
    train.working.arrived_at.get_or_insert(now);
    train.working.release_at = None;
}

fn report_waiting(ctx: &mut RunnerContext<'_>, id: TrainId, what: &str, other_ref: &str) {
    if !first_report(ctx, id) {
        return;
    }
    let train = &ctx.state.trains[id];
    let text = format!(
        "{} waiting to {what} {} at {}",
        train.headcode,
        linked_headcode(ctx, id, other_ref),
        standing_at(ctx.graph, train),
    );
    ctx.log.warning_on_screen(ctx.state.time, text);
}

pub(super) fn joined_by(ctx: &mut RunnerContext<'_>, id: TrainId, join: &JoinedBy) -> bool {
    if !action_due(ctx, id, join.time) {
        return false;
    }
    let train = &ctx.state.trains[id];
    let Some(partner) = ready_partner(ctx, train, &join.other_ref, JoinEnd::FinishJoin) else {
        report_waiting(ctx, id, "be joined by", &join.other_ref);
        return false;
    };
    if partner.failed {
        return false;
    }
    couple(ctx, id, partner.id, join.warning == Some(true))
}

fn refuse_join(ctx: &mut RunnerContext<'_>, id: TrainId) {
    let train = &mut ctx.state.trains[id];
    if train.join_refused {
        return;
    }
    train.join_refused = true;
    let text = format!(
        "{}: A failed train can't join another under timetable control",
        train.headcode
    );
    announce(
        ctx.state,
        ctx.log,
        Announcement {
            level: LogLevel::Warning,
            text,
            screen: None,
            message: None,
        },
    );
}

/// why: the train being joined onto does the couple. This end only waits.
pub(super) fn await_join(ctx: &mut RunnerContext<'_>, id: TrainId, join: &FinishJoin) {
    if !action_due(ctx, id, join.time) {
        return;
    }
    let train = &ctx.state.trains[id];
    if train.failed {
        refuse_join(ctx, id);
        return;
    }
    if ready_partner(ctx, train, &join.other_ref, JoinEnd::JoinedBy).is_none() {
        report_waiting(ctx, id, "join", &join.other_ref);
    }
}

/// why: with neither part working, RailOS leaves a train that can never move. Here it keeps all its power, for a repair to bring back.
fn joined_power(into: &Train, absorbed: &Train) -> (f64, bool) {
    let parts = [into, absorbed];
    let none_work = !parts.iter().any(|part| has_power(part));
    let counted = || parts.iter().filter(|part| none_work || has_power(part));
    let power_w = counted().fold(0.0, |sum, part| sum + part.power_w);
    (power_w, counted().any(|part| part.failed))
}

fn joined_reminder(into: Option<&str>, absorbed: Option<&str>) -> Option<String> {
    let said = |text: Option<&str>| text.is_some_and(|text| !text.is_empty());
    match (into, absorbed) {
        (Some(own), Some(other)) if said(into) && said(absorbed) => Some(format!("{own}; {other}")),
        (_, Some(other)) if said(absorbed) => Some(other.to_owned()),
        _ => into.map(str::to_owned),
    }
}

/// why: a timetabled join and a signaller join both fold one train into the other and remove it.
pub fn merge_train_into(ctx: &mut RunnerContext<'_>, into: TrainId, absorbed: TrainId) {
    let state = &mut *ctx.state;
    let (own, other) = (&state.trains[into], &state.trains[absorbed]);
    let mass = own.mass_kg + other.mass_kg;
    let brake_rate = (own.brake_rate * own.mass_kg + other.brake_rate * other.mass_kg) / mass;
    let (power_w, failed) = joined_power(own, other);
    let max_speed = js::min(own.max_speed, other.max_speed);
    let signaller_max_speed = match (own.signaller_max_speed, other.signaller_max_speed) {
        (Some(a), Some(b)) => Some(js::min(a, b)),
        (a, b) => a.or(b),
    };
    let length_m = own.length_m + other.length_m;
    let reminder = joined_reminder(own.reminder.as_deref(), other.reminder.as_deref());

    let own = &mut state.trains[into];
    own.mass_kg = mass;
    own.brake_rate = brake_rate;
    own.power_w = power_w;
    own.failed = failed;
    own.join_refused = false;
    own.max_speed = max_speed;
    own.signaller_max_speed = signaller_max_speed;
    own.length_m = length_m;
    own.reminder = reminder;

    let other = &mut state.trains[absorbed];
    other.calling_on = false;
    other.calling_on_allowed = false;
    other.working.done = true;
    other.status = TrainStatus::Finished;
    other.speed = 0.0;
    if let Some(signal) = other.allowed_call_on_node.take() {
        clear_calling_on_signal(state, signal);
    }
    let run = state.runs.iter_mut().find(|r| r.train_id == Some(absorbed));
    if let Some(run) = run {
        run.status = RunStatus::Done;
    }
    state.trains.remove(absorbed);
}

/// why: the join waits out the action gap after the later of the two trains reached its action.
fn couple(ctx: &mut RunnerContext<'_>, id: TrainId, partner: TrainId, warned: bool) -> bool {
    let now = ctx.state.time;
    let at = standing_at(ctx.graph, &ctx.state.trains[id]);
    let other = &ctx.state.trains[partner].working;
    let ready = |arrived_at: Option<f64>, extra: f64| arrived_at.unwrap_or(now) + extra;
    let (other_last, other_arrived, other_extra) =
        (other.last_action_at, other.arrived_at, other.extra_dwell);
    let w = &mut ctx.state.trains[id].working;
    let gate = js::max(w.last_action_at, other_last);
    if now < gate + MIN_ACTION_GAP {
        w.last_action_at = gate;
        return false;
    }
    if ready(other_arrived, other_extra) > ready(w.arrived_at, w.extra_dwell) {
        w.arrived_at = other_arrived;
        w.extra_dwell = other_extra;
    }
    merge_train_into(ctx, id, partner);

    let joined = &ctx.state.trains[partner].headcode;
    let text = format!(
        "{} joined by {joined} at {at}",
        ctx.state.trains[id].headcode
    );
    let train = &mut ctx.state.trains[id];
    let mark = mark_of(train, warned, false);
    train.working.index += 1;
    train.working.last_action_at = now;
    train.working.release_at = None;
    train.working.held_reported = false;
    ctx.info(text, mark);
    true
}

#[cfg(test)]
mod tests;
