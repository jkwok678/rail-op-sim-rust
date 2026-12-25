//! The checks on what one service's actions say, in the order they are booked.

use super::{At, IssueCode, IssueList, is_within};
use crate::timetable::time::{SimTime, format_sim_time};
use crate::timetable::types::{
    Action, Service, Split, Stop, Timetable, action_time, creates_train,
};

/// why: a stop with one time is RailOS `HH:MM;Location` — a departure at the
/// first location, an arrival later — so the order check compares like with like.
pub(super) fn validate_times(tt: &Timetable, service: &Service, out: &mut IssueList) {
    let reference = service.reference.as_str();
    let created_at = service
        .actions
        .first()
        .filter(|first| creates_train(first))
        .and_then(action_time);
    if let Some(time) = created_at.filter(|&time| time < tt.start_time) {
        out.error(
            IssueCode::StartBeforeTimetable,
            format!(
                "\"{reference}\" starts at {}, before the timetable does ({}).",
                format_sim_time(time, false),
                format_sim_time(tt.start_time, false)
            ),
            At::Action(reference, 0),
        );
    }

    let mut previous: Option<SimTime> = None;
    let mut seen_location = false;

    for (i, action) in service.actions.iter().enumerate() {
        let at = At::Action(reference, i);

        if action.warning() && !allows_warning(action) {
            let message = if matches!(action, Action::FinishJoin(_)) {
                "A join cannot be marked as a warning on its finish. Mark the other service's join instead."
            } else {
                "A train that stays where it is cannot be marked as a warning."
            };
            out.error(IssueCode::WarningNotAllowed, message, at);
        }

        if let Action::Stop(stop) = action {
            previous = check_stop(out, reference, i, stop, previous, seen_location);
            if stop.arrive.is_some() || stop.depart.is_some() {
                seen_location = true;
            }
            continue;
        }
        if matches!(action, Action::Pass(_)) {
            seen_location = true;
        }
        if let Action::FrontSplit(split) | Action::RearSplit(split) = action {
            check_split_shares(out, split, at);
        }

        let Some(time) = action_time(action) else {
            continue;
        };
        if !time.is_finite() || time < 0.0 {
            out.error(IssueCode::InvalidTime, "That is not a time.", at);
            continue;
        }
        previous = Some(check_order(out, reference, i, previous, time));
    }
}

/// why: RailOS refuses a `W` on `Frh` and `Fjo`; a join warns on the `jbo` end.
pub fn allows_warning(action: &Action) -> bool {
    !matches!(action, Action::FinishJoin(_) | Action::FinishRemainHere(_))
}

/// why: the limits RailOS sets. Each portion must have some mass, but either may be hauled or left without power.
fn check_split_shares(out: &mut IssueList, split: &Split, at: At<'_>) {
    if !is_within(split.mass_percent.unwrap_or(50.0), 1.0, 99.0) {
        out.error(
            IssueCode::SplitShares,
            "The new train must take between 1 and 99% of the mass.",
            at,
        );
    }
    if !is_within(split.power_percent.unwrap_or(50.0), 0.0, 100.0) {
        out.error(
            IssueCode::SplitShares,
            "The new train must take between 0 and 100% of the power.",
            at,
        );
    }
}

fn check_stop(
    out: &mut IssueList,
    reference: &str,
    action_index: usize,
    stop: &Stop,
    previous: Option<SimTime>,
    seen_location: bool,
) -> Option<SimTime> {
    let at = At::Action(reference, action_index);
    if let (Some(arrive), Some(depart)) = (stop.arrive, stop.depart)
        && depart < arrive
    {
        out.error(
            IssueCode::DepartBeforeArrive,
            format!(
                "\"{reference}\" leaves {} at {}, before it arrives at {}.",
                stop.location,
                format_sim_time(depart, false),
                format_sim_time(arrive, false)
            ),
            at,
        );
    }
    let Some((arrive, depart)) = stop_span(stop, seen_location) else {
        out.error(IssueCode::StopWithoutTime, "A stop needs a time.", at);
        return previous;
    };
    if stop
        .min_dwell_seconds
        .is_some_and(|dwell| !is_within(dwell, 0.0, f64::INFINITY))
    {
        out.error(
            IssueCode::InvalidDwell,
            "A minimum dwell cannot be negative.",
            at,
        );
    }
    let mut carried = previous;
    if let Some(arrive) = arrive {
        carried = Some(check_order(out, reference, action_index, carried, arrive));
    }
    Some(check_order(out, reference, action_index, carried, depart))
}

/// When a stop's train arrives, if it does, and leaves.
///
/// why: a lone time at the first location is a departure; anywhere later it is an arrival.
fn stop_span(stop: &Stop, seen_location: bool) -> Option<(Option<SimTime>, SimTime)> {
    match (stop.arrive, stop.depart) {
        (arrive @ Some(_), Some(depart)) => Some((arrive, depart)),
        (Some(arrive), None) => Some((Some(arrive), arrive)),
        (None, Some(depart)) => Some((seen_location.then_some(depart), depart)),
        (None, None) => None,
    }
}

/// why: the later time is carried forward, so one backwards booking does not flag every stop after it.
fn check_order(
    out: &mut IssueList,
    reference: &str,
    action_index: usize,
    previous: Option<SimTime>,
    time: SimTime,
) -> SimTime {
    match previous {
        Some(previous) if time < previous => {
            out.error(
                IssueCode::TimeGoesBackwards,
                format!(
                    "\"{reference}\" is booked at {} after {}.",
                    format_sim_time(time, false),
                    format_sim_time(previous, false)
                ),
                At::Action(reference, action_index),
            );
            previous
        }
        _ => time,
    }
}
