//! Writing a repeating service out as one service for each run.

use indexmap::{IndexMap, IndexSet};

use super::entries::{TimetableEntry, entries_of, with_entries};
use super::repeats::{MAX_RUNS, repeat_headcode, repeat_offset, repeats_alike};
use super::service_refs::unique_ref;
use super::shift_service::shift_action;
use super::text::split_tail;
use super::time::SimTime;
use super::types::{
    Action, FinishNewService, FinishRemainHere, Service, ServiceRef, StartNew, StartNewService,
    Timetable, action_time, creates_train,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RepeatGroup<'a> {
    /// why: the service asked for comes first.
    pub services: Vec<&'a Service>,
    /// why: services that only feed the shuttle or take over from it. They run once, so they are not expanded, but their links change.
    pub edges: Vec<&'a Service>,
    /// why: a linked service with other repeats leaves some runs without a partner, so nothing can be expanded. RailOS calls such a timetable invalid.
    pub mismatch: Option<&'a Service>,
    /// why: how many services the group becomes.
    pub total: i64,
    /// why: how many services the whole timetable would then have.
    pub services_after: u64,
}

struct Link<'a> {
    reference: &'a str,
    edge: bool,
}

fn links_of(action: &Action) -> Vec<Link<'_>> {
    let inner = |reference| Link {
        reference,
        edge: false,
    };
    let edge = |reference| Link {
        reference,
        edge: true,
    };
    match action {
        Action::StartShuttle(a) => vec![edge(&a.from_ref), inner(&a.other_ref)],
        Action::FinishShuttleNewService(a) => vec![edge(&a.next_ref), inner(&a.other_ref)],
        Action::StartFromSplit(a) => vec![inner(&a.from_ref)],
        Action::StartNewService(a) => vec![inner(&a.from_ref)],
        Action::FrontSplit(a) | Action::RearSplit(a) => vec![inner(&a.new_ref)],
        Action::FinishNewService(a) => vec![inner(&a.next_ref)],
        Action::StartNewShuttle(a) => vec![inner(&a.other_ref)],
        Action::FinishShuttleRemainHere(a) => vec![inner(&a.other_ref)],
        Action::JoinedBy(a) => vec![inner(&a.other_ref)],
        Action::FinishJoin(a) => vec![inner(&a.other_ref)],
        Action::StartNew(_)
        | Action::StartFromShuttle(_)
        | Action::Stop(_)
        | Action::Pass(_)
        | Action::ChangeDirection(_)
        | Action::ChangeDescription(_)
        | Action::ChangeMaxSpeed(_)
        | Action::FinishToShuttle(_)
        | Action::FinishRemainHere(_)
        | Action::FinishExit(_) => Vec::new(),
    }
}

/// A service and where it is stored, as two loaded services can share a reference.
type Placed<'a> = (usize, &'a Service);

struct PlacedGroup<'a> {
    services: IndexMap<usize, &'a Service>,
    edges: IndexMap<usize, &'a Service>,
    mismatch: Option<&'a Service>,
    last_run: i64,
}

fn placed_group<'a>(timetable: &'a Timetable, reference: &str) -> Option<PlacedGroup<'a>> {
    let by_ref: IndexMap<&str, Placed> = timetable
        .services
        .iter()
        .enumerate()
        .map(|(at, service)| (service.reference.as_str(), (at, service)))
        .collect();
    let &(first_at, first) = by_ref.get(reference)?;
    let last_run = first.repeat?.count;
    let mut group = PlacedGroup {
        services: IndexMap::from([(first_at, first)]),
        edges: IndexMap::new(),
        mismatch: None,
        last_run,
    };
    let mut next = 0;
    while let Some((_, &service)) = group.services.get_index(next) {
        next += 1;
        for link in service.actions.iter().flat_map(links_of) {
            let Some(&(at, linked)) = by_ref.get(link.reference) else {
                continue;
            };
            if link.edge {
                group.edges.insert(at, linked);
            } else if repeats_alike(linked, first) {
                group.services.insert(at, linked);
            } else {
                group.mismatch.get_or_insert(linked);
            }
        }
    }
    Some(group)
}

impl PlacedGroup<'_> {
    fn total(&self) -> i64 {
        self.last_run
            .saturating_add(1)
            .saturating_mul(self.services.len() as i64)
    }

    /// why: counted before anything is made, as a huge count could never be written out.
    fn services_after(&self, timetable: &Timetable) -> u64 {
        let kept = timetable.services.len().saturating_sub(self.services.len());
        (kept as u64).saturating_add(u64::try_from(self.total()).unwrap_or(0))
    }
}

/// why: in a valid timetable both ends of a link name each other, so following each service's own links goes both ways. Nothing when the service does not repeat.
pub fn repeat_group<'a>(timetable: &'a Timetable, reference: &str) -> Option<RepeatGroup<'a>> {
    let group = placed_group(timetable, reference)?;
    let total = group.total();
    let services_after = group.services_after(timetable);
    Some(RepeatGroup {
        services: group.services.into_values().collect(),
        edges: group.edges.into_values().collect(),
        mismatch: group.mismatch,
        total,
        services_after,
    })
}

/// why: every new reference is settled before any link is written, so the two ends of a link cannot disagree. Indexed by run.
fn new_refs<'a>(
    timetable: &Timetable,
    group: &PlacedGroup<'a>,
) -> IndexMap<&'a str, Vec<ServiceRef>> {
    let mut taken: IndexSet<ServiceRef> = timetable
        .services
        .iter()
        .map(|s| s.reference.clone())
        .collect();
    let mut next_prefix = IndexMap::new();
    let mut refs = IndexMap::new();
    for service in group.services.values() {
        let (stem, _) = split_tail(&service.reference, 4);
        let mut named = vec![service.reference.clone()];
        for run in 1..=group.last_run {
            let wanted = format!("{stem}{}", repeat_headcode(service, run));
            let reference = unique_ref(&wanted, &taken, &mut next_prefix);
            taken.insert(reference.clone());
            named.push(reference);
        }
        refs.insert(service.reference.as_str(), named);
    }
    refs
}

struct Runs<'a> {
    last: i64,
    refs: IndexMap<&'a str, Vec<ServiceRef>>,
    finishes: IndexMap<&'a str, &'a Service>,
}

impl<'a> Runs<'a> {
    fn new(timetable: &Timetable, group: &PlacedGroup<'a>) -> Self {
        Self {
            last: group.last_run,
            refs: new_refs(timetable, group),
            finishes: group
                .services
                .values()
                .map(|&s| (s.reference.as_str(), s))
                .collect(),
        }
    }

    fn ref_of(&self, reference: &str, run: i64) -> ServiceRef {
        usize::try_from(run)
            .ok()
            .and_then(|run| self.refs.get(reference)?.get(run))
            .map_or(reference, String::as_str)
            .to_owned()
    }

    fn finish_time(&self, reference: &str, run: i64) -> Option<SimTime> {
        let service = self.finishes.get(reference)?;
        let time = action_time(service.actions.last()?)?;
        Some(time + repeat_offset(service, run))
    }

    /// why: a shuttle's own times may be a few seconds apart, but both ends of an ordinary link must match. The train changes over at the finish, so that time is kept.
    fn take_over(&self, warning: Option<bool>, time: SimTime, from: &str, run: i64) -> Action {
        Action::StartNewService(StartNewService {
            warning: only_set(warning),
            time: self.finish_time(from, run).unwrap_or(time),
            from_ref: self.ref_of(from, run),
        })
    }
}

fn only_set(warning: Option<bool>) -> Option<bool> {
    warning.filter(|&warning| warning)
}

fn hand_over(warning: Option<bool>, time: SimTime, next_ref: ServiceRef) -> Action {
    Action::FinishNewService(FinishNewService {
        warning: only_set(warning),
        time,
        next_ref,
    })
}

/// why: a shuttle is one train going round, so each outward run after the first takes over from the return run before it.
///
/// Gives nothing for an action that is not a shuttle's.
fn without_shuttle(action: &Action, run: i64, runs: &Runs<'_>) -> Option<Action> {
    match action {
        Action::StartNewShuttle(a) if run == 0 => Some(Action::StartNew(StartNew {
            warning: only_set(a.warning),
            time: a.time,
            rear: a.rear,
            front: a.front,
            signaller_control: None,
        })),
        Action::StartNewShuttle(a) => {
            Some(runs.take_over(a.warning, a.time, &a.other_ref, run - 1))
        }
        Action::StartShuttle(a) if run == 0 => {
            Some(runs.take_over(a.warning, a.time, &a.from_ref, 0))
        }
        Action::StartShuttle(a) => Some(runs.take_over(a.warning, a.time, &a.other_ref, run - 1)),
        // why: a train that stays here has no booked time, and RailOS allows no warning on it.
        Action::FinishShuttleRemainHere(_) if run == runs.last => {
            Some(Action::FinishRemainHere(FinishRemainHere { warning: None }))
        }
        Action::FinishShuttleRemainHere(a) => {
            let next = runs.ref_of(&a.other_ref, run + 1);
            Some(hand_over(a.warning, a.time, next))
        }
        Action::FinishShuttleNewService(a) => {
            let next = if run == runs.last {
                a.next_ref.clone()
            } else {
                runs.ref_of(&a.other_ref, run + 1)
            };
            Some(hand_over(a.warning, a.time, next))
        }
        _ => None,
    }
}

fn relinked(mut action: Action, run: i64, runs: &Runs<'_>) -> Action {
    let link = match &mut action {
        Action::StartFromSplit(a) => Some(&mut a.from_ref),
        Action::StartNewService(a) => Some(&mut a.from_ref),
        Action::FrontSplit(a) | Action::RearSplit(a) => Some(&mut a.new_ref),
        Action::JoinedBy(a) => Some(&mut a.other_ref),
        Action::FinishJoin(a) => Some(&mut a.other_ref),
        Action::FinishNewService(a) => Some(&mut a.next_ref),
        _ => None,
    };
    if let Some(link) = link {
        *link = runs.ref_of(link, run);
    }
    action
}

fn service_for_run(service: &Service, run: i64, runs: &Runs<'_>) -> Service {
    let offset = repeat_offset(service, run);
    let actions: Vec<Action> = service
        .actions
        .iter()
        .map(|action| {
            let shifted = shift_action(action, offset);
            without_shuttle(&shifted, run, runs).unwrap_or_else(|| relinked(shifted, run, runs))
        })
        .collect();
    // why: a later run of a shuttle takes over the first run's train, so figures of its own would be ignored.
    let takes_over = run > 0 && actions.first().is_some_and(|start| !creates_train(start));
    Service {
        reference: runs.ref_of(&service.reference, run),
        description: service.description.clone(),
        train: service.train.filter(|_| !takes_over),
        actions,
        repeat: None,
    }
}

fn relinked_edge(edge: &Service, runs: &Runs<'_>) -> Service {
    let in_group = |reference: &str| runs.finishes.contains_key(reference);
    let actions = edge
        .actions
        .iter()
        .map(|action| match action {
            Action::FinishToShuttle(a) if in_group(&a.next_ref) => {
                hand_over(a.warning, a.time, a.next_ref.clone())
            }
            Action::StartFromShuttle(a) if in_group(&a.from_ref) => {
                runs.take_over(a.warning, a.time, &a.from_ref, runs.last)
            }
            _ => action.clone(),
        })
        .collect();
    Service {
        actions,
        ..edge.clone()
    }
}

/// why: where a service stands in the list decides which waiting train comes on first, so its runs take its place, under the same heading.
fn replace_services(
    timetable: &Timetable,
    replacements: &IndexMap<usize, Vec<Service>>,
) -> Timetable {
    let entries = entries_of(timetable).into_iter().flat_map(|placed| {
        let runs = match placed.entry {
            TimetableEntry::Service(_) => replacements.get(&placed.at),
            TimetableEntry::Comment(_) => None,
        };
        let kept = runs.is_none().then_some(placed.entry);
        runs.into_iter()
            .flatten()
            .map(TimetableEntry::Service)
            .chain(kept)
    });
    with_entries(timetable, entries)
}

/// Gives nothing when the service cannot be expanded.
pub fn expand_repeats(timetable: &Timetable, reference: &str) -> Option<Timetable> {
    let group = placed_group(timetable, reference)?;
    if group.mismatch.is_some() || group.services_after(timetable) > MAX_RUNS {
        return None;
    }
    let runs = Runs::new(timetable, &group);
    let mut replacements = IndexMap::new();
    for (&at, edge) in &group.edges {
        replacements.insert(at, vec![relinked_edge(edge, &runs)]);
    }
    for (&at, service) in &group.services {
        let expanded = (0..=runs.last)
            .map(|run| service_for_run(service, run, &runs))
            .collect();
        replacements.insert(at, expanded);
    }
    Some(replace_services(timetable, &replacements))
}
