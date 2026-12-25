//! Whether the two ends of each split, hand-over and join agree.

use indexmap::{IndexMap, IndexSet};

use super::{At, IssueCode, IssueList, ServicesByRef, index_services_by_ref};
use crate::timetable::repeats::repeats_alike;
use crate::timetable::time::{SimTime, format_sim_time};
use crate::timetable::types::{Action, Timetable, action_time};

struct Reference<'a> {
    service_ref: &'a str,
    action_index: usize,
    target: &'a str,
    time: Option<SimTime>,
}

impl<'a> Reference<'a> {
    fn at(&self) -> At<'a> {
        At::Action(self.service_ref, self.action_index)
    }
}

/// One kind of link, from the end that sends a train and the end that takes it.
struct Links<'a> {
    outgoing: Vec<Reference<'a>>,
    incoming: Vec<Reference<'a>>,
    out_name: &'static str,
    in_name: &'static str,
}

impl Links<'_> {
    fn new(out_name: &'static str, in_name: &'static str) -> Self {
        Self {
            outgoing: Vec::new(),
            incoming: Vec::new(),
            out_name,
            in_name,
        }
    }
}

fn collect_cross_references(tt: &Timetable) -> [Links<'_>; 3] {
    let mut splits = Links::new("split", "start from a split");
    let mut handovers = Links::new("hand-over", "take-over");
    let mut joins = Links::new("join", "wait to be joined");

    for service in &tt.services {
        for (action_index, action) in service.actions.iter().enumerate() {
            let (list, target) = match action {
                Action::FrontSplit(a) | Action::RearSplit(a) => (&mut splits.outgoing, &a.new_ref),
                Action::StartFromSplit(a) => (&mut splits.incoming, &a.from_ref),
                Action::FinishNewService(a) => (&mut handovers.outgoing, &a.next_ref),
                Action::StartNewService(a) => (&mut handovers.incoming, &a.from_ref),
                Action::FinishJoin(a) => (&mut joins.outgoing, &a.other_ref),
                Action::JoinedBy(a) => (&mut joins.incoming, &a.other_ref),
                Action::StartNew(_)
                | Action::StartNewShuttle(_)
                | Action::StartShuttle(_)
                | Action::StartFromShuttle(_)
                | Action::Stop(_)
                | Action::Pass(_)
                | Action::ChangeDirection(_)
                | Action::ChangeDescription(_)
                | Action::ChangeMaxSpeed(_)
                | Action::FinishToShuttle(_)
                | Action::FinishRemainHere(_)
                | Action::FinishExit(_)
                | Action::FinishShuttleRemainHere(_)
                | Action::FinishShuttleNewService(_) => continue,
            };
            list.push(Reference {
                service_ref: &service.reference,
                action_index,
                target,
                time: action_time(action),
            });
        }
    }
    [splits, handovers, joins]
}

fn validate_reference_target(
    reference: &Reference<'_>,
    by_ref: &ServicesByRef<'_>,
    out: &mut IssueList,
) {
    let Reference {
        service_ref,
        target,
        ..
    } = reference;
    if !by_ref.contains_key(target) {
        out.error(
            IssueCode::UnknownServiceRef,
            format!("\"{service_ref}\" refers to \"{target}\", which is not in this timetable."),
            reference.at(),
        );
    }
    if target == service_ref {
        out.error(
            IssueCode::SelfReference,
            format!("\"{service_ref}\" refers to itself."),
            reference.at(),
        );
    }
}

/// why: RailOS pairs each link from both ends — a split and its portion, a
/// finish and its successor, a join and a `joinedBy` — and both ends must name
/// each other at the same time. A one-sided link is the mistake.
pub(super) fn validate_cross_references(tt: &Timetable, out: &mut IssueList) {
    let by_ref = index_services_by_ref(tt);
    let all = collect_cross_references(tt);

    // why: unknown names are reported once here, so pairing only matches services that exist.
    for links in &all {
        for reference in links.outgoing.iter().chain(&links.incoming) {
            validate_reference_target(reference, &by_ref, out);
        }
    }
    for links in &all {
        pair_up(out, &by_ref, links);
    }
}

fn check_pair_agrees(
    out: &mut IssueList,
    by_ref: &ServicesByRef<'_>,
    from: &Reference<'_>,
    to: &Reference<'_>,
) {
    if let (Some(from_time), Some(to_time)) = (from.time, to.time)
        && from_time != to_time
    {
        out.error(
            IssueCode::ReferenceTimeMismatch,
            format!(
                "\"{}\" is booked at {} but \"{}\" answers at {}.",
                from.service_ref,
                format_sim_time(from_time, false),
                to.service_ref,
                format_sim_time(to_time, false)
            ),
            from.at(),
        );
    }
    if let (Some(owner), Some(partner)) = (by_ref.get(from.service_ref), by_ref.get(to.service_ref))
        && !repeats_alike(owner, partner)
    {
        out.error(
            IssueCode::RepeatMismatch,
            format!(
                "\"{}\" and \"{}\" are linked, so they must repeat on the same interval, increment and count, or not at all.",
                from.service_ref, to.service_ref
            ),
            from.at(),
        );
    }
}

/// why: a leftover is reported on the end that named it, because that is the row the user can fix.
fn pair_up(out: &mut IssueList, by_ref: &ServicesByRef<'_>, links: &Links<'_>) {
    let Links {
        outgoing,
        incoming,
        out_name,
        in_name,
    } = links;
    let mut matched = IndexSet::new();
    let mut by_owner: IndexMap<&str, Vec<(usize, &Reference<'_>)>> = IndexMap::new();
    for (i, reference) in incoming.iter().enumerate() {
        let owned = by_owner.entry(reference.service_ref).or_default();
        owned.push((i, reference));
    }

    for from in outgoing {
        if !by_ref.contains_key(from.target) {
            continue; // why: already reported as an unknown service.
        }
        let mut matches = by_owner
            .get(from.target)
            .into_iter()
            .flatten()
            .filter(|(_, to)| to.target == from.service_ref);
        let Some(&(i, to)) = matches.next() else {
            out.error(
                IssueCode::UnmatchedReference,
                format!(
                    "\"{0}\" names \"{1}\" as its {out_name}, but \"{1}\" does not {in_name} from it.",
                    from.service_ref, from.target
                ),
                from.at(),
            );
            continue;
        };
        if matches.next().is_some() {
            out.error(
                IssueCode::AmbiguousReference,
                format!(
                    "\"{}\" refers back to \"{}\" more than once.",
                    from.target, from.service_ref
                ),
                from.at(),
            );
        }
        matched.insert(i);
        check_pair_agrees(out, by_ref, from, to);
    }

    for (i, to) in incoming.iter().enumerate() {
        // why: a name that is not there was already reported as an unknown service.
        if matched.contains(&i) || !by_ref.contains_key(to.target) {
            continue;
        }
        out.error(
            IssueCode::UnmatchedReference,
            format!(
                "\"{0}\" expects to {in_name} from \"{1}\", but \"{1}\" has no matching {out_name}.",
                to.service_ref, to.target
            ),
            to.at(),
        );
    }
}
