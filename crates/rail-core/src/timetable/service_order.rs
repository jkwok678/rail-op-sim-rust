//! Placing, moving and sorting the entries of a timetable.

use std::cmp::Ordering;

use indexmap::{IndexMap, IndexSet};

use super::entries::{PlacedEntry, TimetableEntry, entries_of, with_entries};
use super::service_refs::unique_ref;
use super::types::{Service, ServiceRef, Timetable, action_time};

/// why: a copy of 1A01 is most likely the next train, so it counts up as a repeat does, wrapping at 100.
fn next_free_ref(reference: &str, taken: &IndexSet<ServiceRef>) -> ServiceRef {
    if !taken.contains(reference) {
        return reference.to_owned();
    }
    let digits = reference
        .len()
        .checked_sub(2)
        .and_then(|at| reference.split_at_checked(at))
        .filter(|(_, tail)| tail.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|(stem, tail)| Some((stem, tail.parse::<u32>().ok()?)));
    digits
        .and_then(|(stem, number)| {
            (1..100)
                .map(|step| format!("{stem}{:02}", (number + step) % 100))
                .find(|candidate| !taken.contains(candidate))
        })
        .unwrap_or_else(|| unique_ref(reference, taken, &mut IndexMap::new()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct InsertedEntry {
    pub timetable: Timetable,
    /// why: where it went in the whole list.
    pub at: usize,
}

/// why: `above` is a place in the whole list, where a heading counts too. None puts the entry at the end.
pub fn insert_entry_below(
    timetable: &Timetable,
    above: Option<usize>,
    entry: TimetableEntry<'_>,
) -> InsertedEntry {
    let renamed;
    let entry = match entry {
        TimetableEntry::Comment(_) => entry,
        TimetableEntry::Service(service) => {
            let taken = timetable
                .services
                .iter()
                .map(|s| s.reference.clone())
                .collect();
            renamed = Service {
                reference: next_free_ref(&service.reference, &taken),
                ..service.clone()
            };
            TimetableEntry::Service(&renamed)
        }
    };
    let mut entries: Vec<_> = entries_of(timetable).iter().map(|e| e.entry).collect();
    let at = above.map_or(entries.len(), |above| above + 1);
    entries.insert(at.min(entries.len()), entry);
    InsertedEntry {
        timetable: with_entries(timetable, entries),
        at,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
}

/// why: an entry swaps with whatever is next to it, so passing a heading moves a service into another section.
///
/// Gives nothing when the entry cannot move.
pub fn move_entry(
    timetable: &Timetable,
    from: usize,
    direction: MoveDirection,
) -> Option<Timetable> {
    let mut entries: Vec<_> = entries_of(timetable).iter().map(|e| e.entry).collect();
    let to = match direction {
        MoveDirection::Up => from.checked_sub(1)?,
        MoveDirection::Down => from + 1,
    };
    if from.max(to) >= entries.len() {
        return None;
    }
    entries.swap(from, to);
    Some(with_entries(timetable, entries))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceOrder {
    Timetable,
    Reference,
    Time,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedService<'a> {
    pub service: &'a Service,
    /// why: where it is stored. Two loaded services can share a reference, so an edit from a sorted list must name the place.
    pub at: usize,
}

fn start_of(service: &Service) -> f64 {
    service
        .actions
        .first()
        .and_then(action_time)
        .unwrap_or(f64::INFINITY)
}

fn compare(order: ServiceOrder, a: &Service, b: &Service) -> Ordering {
    match order {
        ServiceOrder::Timetable => Ordering::Equal,
        // why: by character code, as RailOS sorts, so the order does not change with the reader's language.
        ServiceOrder::Reference => a.reference.encode_utf16().cmp(b.reference.encode_utf16()),
        ServiceOrder::Time => start_of(a).total_cmp(&start_of(b)),
    }
}

pub fn services_in_order(services: &[Service], order: ServiceOrder) -> Vec<PlacedService<'_>> {
    let mut placed: Vec<_> = services
        .iter()
        .enumerate()
        .map(|(at, service)| PlacedService { service, at })
        .collect();
    placed.sort_by(|a, b| compare(order, a.service, b.service));
    placed
}

/// why: RailOS shows comments first in a sorted list, since a heading means nothing once its services have moved.
pub fn entries_in_order(timetable: &Timetable, order: ServiceOrder) -> Vec<PlacedEntry<'_>> {
    let mut entries = entries_of(timetable);
    if order == ServiceOrder::Timetable {
        return entries;
    }
    entries.retain(|placed| matches!(placed.entry, TimetableEntry::Comment(_)));
    entries.extend(
        services_in_order(&timetable.services, order)
            .into_iter()
            .map(|PlacedService { service, at }| PlacedEntry {
                entry: TimetableEntry::Service(service),
                at,
            }),
    );
    entries
}
