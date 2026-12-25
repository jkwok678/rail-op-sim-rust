//! Whether shuttles, their feeders and what they end as fit together.

use indexmap::IndexSet;

use super::{At, IssueCode, IssueList, ServicesByRef, index_services_by_ref, last_index};
use crate::timetable::repeats::repeats_alike;
use crate::timetable::time::{SimTime, format_sim_time};
use crate::timetable::types::{Action, Service, Timetable};

/// why: RailOS allows this many seconds of slack on a shuttle's repeat times.
const SHUTTLE_REPEAT_SLACK_SECONDS: f64 = 10.0;

/// How a shuttle's last action goes back to the start of the pair.
struct ShuttleFinish<'a> {
    time: SimTime,
    other_ref: &'a str,
}

fn own_shuttle_finish(service: &Service) -> Option<ShuttleFinish<'_>> {
    match service.actions.last()? {
        Action::FinishShuttleRemainHere(a) => Some(ShuttleFinish {
            time: a.time,
            other_ref: &a.other_ref,
        }),
        Action::FinishShuttleNewService(a) => Some(ShuttleFinish {
            time: a.time,
            other_ref: &a.other_ref,
        }),
        _ => None,
    }
}

/// why: a shuttle is a pair that names each other, a feeder with no repeat of
/// its own, and a tail that starts when the last repeat finishes. RailOS checks
/// those apart from ordinary cross-references.
pub(super) fn validate_shuttles(tt: &Timetable, out: &mut IssueList) {
    let by_ref = index_services_by_ref(tt);

    for service in &tt.services {
        validate_shuttle_repeat_rules(service, out);
    }
    let mut claimed_finishes = IndexSet::new();
    for service in &tt.services {
        validate_shuttle_start(service, &by_ref, &mut claimed_finishes, out);
    }
    for service in &tt.services {
        validate_unclaimed_shuttle_finish(service, &by_ref, &claimed_finishes, out);
    }
    for service in &tt.services {
        validate_start_from_shuttle(service, &by_ref, out);
        validate_finish_to_shuttle_actions(service, &by_ref, out);
        validate_shuttle_tail(service, &by_ref, out);
    }
}

fn report_unknown(owner_ref: &str, target_ref: &str, at: At<'_>, out: &mut IssueList) {
    out.error(
        IssueCode::UnknownServiceRef,
        format!("\"{owner_ref}\" refers to \"{target_ref}\", which is not in this timetable."),
        at,
    );
}

fn lookup_shuttle_ref<'a>(
    by_ref: &ServicesByRef<'a>,
    owner_ref: &str,
    target_ref: &str,
    at: At<'_>,
    out: &mut IssueList,
) -> Option<&'a Service> {
    let Some(&target) = by_ref.get(target_ref) else {
        report_unknown(owner_ref, target_ref, at, out);
        return None;
    };
    if target_ref == owner_ref {
        out.error(
            IssueCode::SelfReference,
            format!("\"{owner_ref}\" refers to itself."),
            at,
        );
        return None;
    }
    Some(target)
}

fn validate_shuttle_repeat_rules(service: &Service, out: &mut IssueList) {
    let reference = service.reference.as_str();
    let at = At::Service(reference);
    let start = service.actions.first();
    let shuttles = matches!(
        start,
        Some(Action::StartNewShuttle(_) | Action::StartShuttle(_))
    ) || own_shuttle_finish(service).is_some();
    if shuttles && service.repeat.is_none() {
        out.error(
            IssueCode::ShuttleNeedsRepeat,
            format!("\"{reference}\" is a shuttle, so it needs a repeat."),
            at,
        );
    }
    if shuttles && service.repeat.is_some_and(|repeat| repeat.count < 1) {
        out.error(
            IssueCode::ShuttleNeedsRepeat,
            format!("\"{reference}\" must run at least one repeat."),
            at,
        );
    }
    let links_without_repeating = matches!(start, Some(Action::StartFromShuttle(_)))
        || matches!(service.actions.last(), Some(Action::FinishToShuttle(_)));
    if links_without_repeating && service.repeat.is_some() {
        out.error(
            IssueCode::ShuttleNoRepeat,
            format!(
                "\"{reference}\" links a shuttle without itself repeating, so it cannot have a repeat."
            ),
            at,
        );
    }
    if matches!(start, Some(Action::StartNewShuttle(_)))
        && service
            .train
            .is_some_and(|train| train.start_speed_kmh != 0.0)
    {
        out.error(
            IssueCode::ShuttleStartSpeed,
            format!("\"{reference}\" starts a shuttle, so it must start from rest."),
            at,
        );
    }
}

fn validate_shuttle_pair_timing(
    service: &Service,
    other: &Service,
    start_time: SimTime,
    finish_time: SimTime,
    at: At<'_>,
    out: &mut IssueList,
) {
    let (Some(repeat), Some(_)) = (&service.repeat, &other.repeat) else {
        return;
    };
    if !repeats_alike(service, other) {
        out.error(
            IssueCode::ShuttleRepeatMismatch,
            format!(
                "\"{}\" and \"{}\" must repeat on the same interval, increment and count.",
                service.reference, other.reference
            ),
            at,
        );
    }
    let expected = start_time + repeat.interval_minutes * 60.0;
    if (expected - finish_time).abs() > SHUTTLE_REPEAT_SLACK_SECONDS {
        out.error(
            IssueCode::ShuttleTime,
            format!(
                "\"{}\" should finish its first shuttle leg at {}.",
                other.reference,
                format_sim_time(expected, false)
            ),
            At::Action(&other.reference, last_index(other)),
        );
    }
}

fn validate_shuttle_feeder(
    service_ref: &str,
    from_ref: &str,
    by_ref: &ServicesByRef<'_>,
    at: At<'_>,
    out: &mut IssueList,
) {
    let Some(feeder) = lookup_shuttle_ref(by_ref, service_ref, from_ref, at, out) else {
        return;
    };
    let hands_over = feeder
        .actions
        .iter()
        .any(|a| matches!(a, Action::FinishToShuttle(finish) if finish.next_ref == service_ref));
    if !hands_over {
        out.error(
            IssueCode::UnmatchedReference,
            format!(
                "\"{service_ref}\" expects to start a shuttle from \"{from_ref}\", but \"{from_ref}\" does not hand over to it."
            ),
            at,
        );
    }
}

fn validate_shuttle_start<'a>(
    service: &'a Service,
    by_ref: &ServicesByRef<'a>,
    claimed_finishes: &mut IndexSet<&'a str>,
    out: &mut IssueList,
) {
    let reference = service.reference.as_str();
    let at = At::Action(reference, 0);
    let (start_time, other_ref) = match service.actions.first() {
        Some(Action::StartNewShuttle(start)) => (start.time, &start.other_ref),
        Some(Action::StartShuttle(start)) => {
            validate_shuttle_feeder(reference, &start.from_ref, by_ref, at, out);
            (start.time, &start.other_ref)
        }
        _ => return,
    };

    let Some(&other) = by_ref.get(other_ref.as_str()) else {
        report_unknown(reference, other_ref, at, out);
        return;
    };
    claimed_finishes.insert(&other.reference);
    let Some(finish) = own_shuttle_finish(other).filter(|f| f.other_ref == reference) else {
        out.error(
            IssueCode::UnmatchedReference,
            format!(
                "\"{reference}\" alternates with \"{0}\", but \"{0}\" does not shuttle back to it.",
                other.reference
            ),
            at,
        );
        return;
    };
    validate_shuttle_pair_timing(service, other, start_time, finish.time, at, out);
    let linked = shuttle_finish(by_ref, service);
    if linked.is_none_or(|finish| finish.other_ref != reference) {
        out.error(
            IssueCode::ShuttleIntegrity,
            format!("\"{reference}\" never shuttles back to its own start."),
            at,
        );
    }
}

fn validate_unclaimed_shuttle_finish(
    service: &Service,
    by_ref: &ServicesByRef<'_>,
    claimed_finishes: &IndexSet<&str>,
    out: &mut IssueList,
) {
    let reference = service.reference.as_str();
    let Some(ShuttleFinish { other_ref, .. }) = own_shuttle_finish(service) else {
        return;
    };
    if claimed_finishes.contains(reference) {
        return;
    }
    let at = At::Action(reference, last_index(service));
    if by_ref.contains_key(other_ref) {
        out.error(
            IssueCode::UnmatchedReference,
            format!(
                "\"{reference}\" shuttles back to \"{other_ref}\", but that service does not alternate with it."
            ),
            at,
        );
    } else {
        report_unknown(reference, other_ref, at, out);
    }
}

fn validate_start_from_shuttle(service: &Service, by_ref: &ServicesByRef<'_>, out: &mut IssueList) {
    let Some(Action::StartFromShuttle(start)) = service.actions.first() else {
        return;
    };
    let reference = service.reference.as_str();
    let from_ref = start.from_ref.as_str();
    let at = At::Action(reference, 0);
    let Some(shuttle) = lookup_shuttle_ref(by_ref, reference, from_ref, at, out) else {
        return;
    };
    let forms_it = matches!(
        shuttle.actions.last(),
        Some(Action::FinishShuttleNewService(finish)) if finish.next_ref == reference
    );
    if !forms_it {
        out.error(
            IssueCode::UnmatchedReference,
            format!(
                "\"{reference}\" expects to take over from shuttle \"{from_ref}\", but \"{from_ref}\" does not form it."
            ),
            at,
        );
    }
}

fn validate_finish_to_shuttle_actions(
    service: &Service,
    by_ref: &ServicesByRef<'_>,
    out: &mut IssueList,
) {
    let reference = service.reference.as_str();
    for (i, action) in service.actions.iter().enumerate() {
        let Action::FinishToShuttle(finish) = action else {
            continue;
        };
        let next_ref = finish.next_ref.as_str();
        let at = At::Action(reference, i);
        let Some(shuttle) = lookup_shuttle_ref(by_ref, reference, next_ref, at, out) else {
            continue;
        };
        match shuttle.actions.first() {
            Some(Action::StartShuttle(start)) if start.from_ref == reference => {
                if start.time != finish.time {
                    out.error(
                        IssueCode::ShuttleTime,
                        format!(
                            "\"{next_ref}\" should start when \"{reference}\" hands it over, at {}.",
                            format_sim_time(finish.time, false)
                        ),
                        at,
                    );
                }
            }
            _ => out.error(
                IssueCode::UnmatchedReference,
                format!(
                    "\"{reference}\" hands over to shuttle \"{next_ref}\", but that shuttle does not start from it."
                ),
                at,
            ),
        }
    }
}

fn validate_shuttle_tail(service: &Service, by_ref: &ServicesByRef<'_>, out: &mut IssueList) {
    let Some(Action::FinishShuttleNewService(finish)) = service.actions.last() else {
        return;
    };
    let reference = service.reference.as_str();
    let next_ref = finish.next_ref.as_str();
    let at = At::Action(reference, last_index(service));
    let Some(tail) = lookup_shuttle_ref(by_ref, reference, next_ref, at, out) else {
        return;
    };
    let tail_start = match tail.actions.first() {
        Some(Action::StartFromShuttle(start)) if start.from_ref == reference => start,
        _ => {
            out.error(
                IssueCode::UnmatchedReference,
                format!(
                    "\"{reference}\" forms \"{next_ref}\" after its last repeat, but that service does not take over from it."
                ),
                at,
            );
            return;
        }
    };
    let Some(repeat) = &service.repeat else {
        return;
    };
    let expected = finish.time + repeat.count as f64 * repeat.interval_minutes * 60.0;
    if (tail_start.time - expected).abs() > SHUTTLE_REPEAT_SLACK_SECONDS {
        out.error(
            IssueCode::ShuttleTime,
            format!(
                "\"{next_ref}\" should start at {}, when \"{reference}\" finishes its last repeat.",
                format_sim_time(expected, false)
            ),
            At::Action(next_ref, 0),
        );
    }
}

/// why: nothing when the chain leaves the shuttle or loops, so a broken link is reported rather than followed forever.
fn shuttle_finish<'a>(by_ref: &ServicesByRef<'a>, start: &'a Service) -> Option<ShuttleFinish<'a>> {
    let mut seen = IndexSet::new();
    let mut current = start;
    while seen.insert(current.reference.as_str()) {
        if let Some(finish) = own_shuttle_finish(current) {
            return Some(finish);
        }
        let Some(Action::FinishNewService(last)) = current.actions.last() else {
            return None;
        };
        current = by_ref.get(last.next_ref.as_str())?;
    }
    None
}
