//! Changes of direction that look missing or unneeded, and trains that start facing buffers.

use indexmap::{IndexMap, IndexSet};

use super::facing_buffers::faces_buffers;
use crate::map::RailMap;
use crate::timetable::{
    Action, CellInfo, Service, ServiceRef, Timetable, creates_train, describe_cell,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DirectionCheck {
    StartsFacingBuffers,
    ChangeMayBeMissing,
    ChangeMayBeUnneeded,
}

/// why: hints, not errors. A loop line really does visit a place twice without changing direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectionFinding {
    pub check: DirectionCheck,
    pub reference: ServiceRef,
    pub action_index: usize,
    /// why: nothing when the train is on track with no name.
    pub location: Option<String>,
}

#[derive(Clone, Copy)]
struct Step<'a> {
    reference: &'a str,
    action_index: usize,
    action: &'a Action,
}

/// why: one train's whole journey, through every service it runs as.
type Sequence<'a> = Vec<Step<'a>>;

struct Visit<'a> {
    step: Step<'a>,
    location: String,
    is_exit: bool,
}

/// why: a stretch of a journey between changes of direction, starting with the change that began it.
struct Leg<'a> {
    change: Option<(Step<'a>, Option<String>)>,
    visits: Vec<Visit<'a>>,
}

fn is_followed(service: &Service) -> bool {
    service.actions.first().is_some_and(|start| {
        creates_train(start)
            && !matches!(start, Action::StartNew(a) if a.signaller_control == Some(true))
    })
}

fn next_ref_of(service: &Service) -> Option<&str> {
    match service.actions.last()? {
        Action::FinishNewService(a) => Some(&a.next_ref),
        Action::FinishToShuttle(a) => Some(&a.next_ref),
        Action::FinishShuttleNewService(a) => Some(&a.next_ref),
        _ => None,
    }
}

/// why: a new train, or the portion a split made, which shares the journey before it.
struct Train<'a> {
    reference: &'a str,
    before: Sequence<'a>,
}

fn sequences_of(services: &[Service]) -> Vec<Sequence<'_>> {
    // why: a service takes over from one other only, so following each once loses nothing and cannot go round for ever.
    let mut waiting: IndexMap<&str, &Service> = IndexMap::new();
    for service in services {
        waiting.entry(&service.reference).or_insert(service);
    }
    let mut trains: Vec<Train<'_>> = services
        .iter()
        .filter(|service| is_followed(service))
        .map(|service| Train {
            reference: &service.reference,
            before: Vec::new(),
        })
        .collect();
    let mut sequences = Vec::new();
    let mut at = 0;
    while let Some(train) = trains.get_mut(at) {
        at += 1;
        let mut sequence = std::mem::take(&mut train.before);
        let mut service = waiting.swap_remove(train.reference);
        while let Some(current) = service {
            for (action_index, action) in current.actions.iter().enumerate() {
                sequence.push(Step {
                    reference: &current.reference,
                    action_index,
                    action,
                });
                if let Action::FrontSplit(split) | Action::RearSplit(split) = action {
                    trains.push(Train {
                        reference: &split.new_ref,
                        before: sequence.clone(),
                    });
                }
            }
            service = next_ref_of(current).and_then(|next| waiting.swap_remove(next));
        }
        sequences.push(sequence);
    }
    sequences
}

struct PlaceSeen {
    name: Option<String>,
    is_exit: bool,
}

impl From<CellInfo> for PlaceSeen {
    fn from(info: CellInfo) -> Self {
        Self {
            name: info.name,
            is_exit: info.is_exit,
        }
    }
}

fn place_of(map: &RailMap, action: &Action) -> Option<PlaceSeen> {
    let called = |name: &str| PlaceSeen {
        name: Some(name.to_owned()),
        is_exit: false,
    };
    let (rear, front) = match action {
        Action::Stop(a) => return Some(called(&a.location)),
        Action::Pass(a) => return Some(called(&a.location)),
        Action::StartNew(a) => (a.rear, a.front),
        Action::StartNewShuttle(a) => (a.rear, a.front),
        // why: a train may leave by any of several exits, and RailOS takes the first.
        Action::FinishExit(a) => return Some(describe_cell(map, *a.exits.first()?).into()),
        _ => return None,
    };
    let behind = describe_cell(map, rear);
    let info = if behind.is_exit || behind.name.is_some() {
        behind
    } else {
        describe_cell(map, front)
    };
    Some(info.into())
}

fn legs_of<'a>(map: &RailMap, sequence: &[Step<'a>]) -> Vec<Leg<'a>> {
    let mut legs = Vec::new();
    let mut leg = Leg {
        change: None,
        visits: Vec::new(),
    };
    let mut standing: Option<String> = None;
    for &step in sequence {
        if matches!(step.action, Action::ChangeDirection(_)) {
            let visits = standing
                .iter()
                .map(|location| Visit {
                    step,
                    location: location.clone(),
                    is_exit: false,
                })
                .collect();
            let next = Leg {
                change: Some((step, standing.clone())),
                visits,
            };
            legs.push(std::mem::replace(&mut leg, next));
            continue;
        }
        let Some(PlaceSeen { name, is_exit }) = place_of(map, step.action) else {
            continue;
        };
        if let Some(location) = name.clone() {
            leg.visits.push(Visit {
                step,
                location,
                is_exit,
            });
        }
        if !matches!(step.action, Action::Pass(_)) {
            standing = name.filter(|_| !is_exit);
        }
    }
    legs.push(leg);
    legs
}

fn finding(check: DirectionCheck, step: Step<'_>, location: Option<&str>) -> DirectionFinding {
    DirectionFinding {
        check,
        reference: step.reference.to_owned(),
        action_index: step.action_index,
        location: location.map(str::to_owned),
    }
}

fn facing_buffers(map: &RailMap, sequence: &[Step<'_>]) -> Option<DirectionFinding> {
    let start = *sequence.first()?;
    let (rear, front) = match start.action {
        Action::StartNew(a) => (a.rear, a.front),
        Action::StartNewShuttle(a) => (a.rear, a.front),
        _ => return None,
    };
    let turns = sequence
        .get(1)
        .is_some_and(|next| matches!(next.action, Action::ChangeDirection(_)));
    if turns || !faces_buffers(map, rear, front) {
        return None;
    }
    let location = place_of(map, start.action).and_then(|place| place.name);
    Some(finding(
        DirectionCheck::StartsFacingBuffers,
        start,
        location.as_deref(),
    ))
}

fn return_in<'l, 'a>(leg: &'l Leg<'a>) -> Option<&'l Visit<'a>> {
    for (i, first) in leg.visits.iter().enumerate() {
        let mut rest = leg.visits.iter().skip(i + 1);
        // why: `find` takes the first place elsewhere, leaving those after it to be searched.
        rest.find(|visit| visit.location != first.location)?;
        if let Some(back) = rest.find(|visit| visit.location == first.location) {
            return Some(back);
        }
    }
    None
}

/// why: one missing change makes every place after it look wrong, so RailOS gives only the first.
fn missing_change(legs: &[Leg<'_>]) -> Option<DirectionFinding> {
    let back = legs.iter().find_map(return_in)?;
    Some(finding(
        DirectionCheck::ChangeMayBeMissing,
        back.step,
        Some(&back.location),
    ))
}

/// why: an exit can share its name with the station beside it, and leaving by it is not standing there.
fn places_away_from<'l>(location: Option<&str>, leg: &'l Leg<'_>) -> IndexSet<&'l str> {
    leg.visits
        .iter()
        .filter(|visit| visit.is_exit || location != Some(visit.location.as_str()))
        .map(|visit| visit.location.as_str())
        .collect()
}

fn unneeded_changes<'l>(legs: &'l [Leg<'_>]) -> impl Iterator<Item = DirectionFinding> + 'l {
    legs.iter()
        .zip(legs.iter().skip(1))
        .filter_map(|(before, after)| {
            let (step, location) = after.change.as_ref()?;
            let location = location.as_deref();
            let earlier = places_away_from(location, before);
            let later = places_away_from(location, after);
            let both = later.iter().any(|place| earlier.contains(place));
            (!both).then(|| finding(DirectionCheck::ChangeMayBeUnneeded, *step, location))
        })
}

pub fn check_directions(timetable: &Timetable, map: &RailMap) -> Vec<DirectionFinding> {
    // why: after a split two journeys share a past, and both would report it.
    let mut findings = IndexMap::new();
    for sequence in sequences_of(&timetable.services) {
        let legs = legs_of(map, &sequence);
        let found = facing_buffers(map, &sequence)
            .into_iter()
            .chain(missing_change(&legs))
            .chain(unneeded_changes(&legs));
        for found in found {
            let key = (found.check, found.reference.clone(), found.action_index);
            findings.insert(key, found);
        }
    }
    findings.into_values().collect()
}
