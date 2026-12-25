//! Trains that arrive at, or leave, a place close together.

use std::cmp::Ordering;

use indexmap::{IndexMap, IndexSet};

use super::locale_compare;
use super::occupancy::{minute_of, place_of, rows_by_location};
use crate::timetable::{
    Action, Place, ServiceRef, SimTime, Working, WorkingEvent, starts_standing,
};

/// why: in whole minutes, where 0 means the same minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClashRanges {
    pub arrivals: u32,
    pub departures: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClashTrain {
    pub reference: ServiceRef,
    /// why: 0 is the service itself and 1 its first repeat.
    pub run: i64,
    pub time: SimTime,
    /// why: trains with one letter come from, or go to, a place in common, so they are likely to need the same line.
    pub letter: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClashRow {
    pub location: String,
    pub trains: Vec<ClashTrain>,
    pub platforms: usize,
    /// why: one line's trains take every platform, so it is already true when the two numbers are equal.
    pub full: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClashCheck {
    pub within_minutes: u32,
    pub rows: Vec<ClashRow>,
}

#[derive(Debug, Clone)]
struct Movement {
    /// Which working, among those being checked.
    working: usize,
    location: String,
    time: SimTime,
    /// Which of the run's legs.
    leg: usize,
    /// why: where in the leg it is, to tell the calls before it from those after.
    at: usize,
}

struct RunMovements {
    working: usize,
    arrivals: Vec<Movement>,
    departures: Vec<Movement>,
    /// why: a train's calls between two changes of direction, since after one it goes back along the line it came by.
    legs: Vec<Vec<String>>,
    standing_at: Option<String>,
}

impl RunMovements {
    fn new(
        working: usize,
        run: &Working<'_>,
        name_of: &impl Fn(Option<Place<'_>>) -> Option<String>,
    ) -> Self {
        let mut movements = Self {
            working,
            arrivals: Vec::new(),
            departures: Vec::new(),
            legs: vec![Vec::new()],
            standing_at: None,
        };
        for event in &run.events {
            movements.follow(run, event, name_of);
        }
        movements
    }

    fn follow(
        &mut self,
        run: &Working<'_>,
        event: &WorkingEvent<'_>,
        name_of: &impl Fn(Option<Place<'_>>) -> Option<String>,
    ) {
        if matches!(event.action, Action::ChangeDirection(_)) {
            self.legs.push(Vec::new());
        }
        let Some(location) = name_of(place_of(event)) else {
            return;
        };
        if event.action_index == 0 {
            self.start(run, &location, event.time);
        }
        if let Some(times) = event.stop_times {
            self.arrive(&location, times.arrive);
            self.depart(&location, times.depart);
        }
        if matches!(event.action, Action::Pass(_) | Action::FinishExit(_)) {
            self.arrive(&location, event.time);
        }
        if matches!(event.action, Action::Pass(_)) {
            self.depart(&location, event.time);
        }
    }

    fn start(&mut self, run: &Working<'_>, location: &str, time: Option<SimTime>) {
        if starts_standing(run.service) {
            self.call(location);
            self.standing_at = Some(location.to_owned());
        } else {
            self.depart(location, time);
        }
    }

    fn arrive(&mut self, location: &str, time: Option<SimTime>) {
        // why: a service that takes over a train can book a stop where the train already stands.
        let Some(time) = time.filter(|_| self.standing_at.as_deref() != Some(location)) else {
            return;
        };
        let movement = self.movement(location, time);
        self.arrivals.push(movement);
        self.standing_at = Some(location.to_owned());
    }

    fn depart(&mut self, location: &str, time: Option<SimTime>) {
        let Some(time) = time else {
            return;
        };
        let movement = self.movement(location, time);
        self.departures.push(movement);
        self.standing_at = None;
    }

    fn movement(&mut self, location: &str, time: SimTime) -> Movement {
        let at = self.call(location);
        Movement {
            working: self.working,
            location: location.to_owned(),
            time,
            leg: self.legs.len().saturating_sub(1),
            at,
        }
    }

    /// Where in the latest leg the call is.
    fn call(&mut self, location: &str) -> usize {
        let Some(leg) = self.legs.last_mut() else {
            return 0;
        };
        if leg.last().map(String::as_str) != Some(location) {
            leg.push(location.to_owned());
        }
        leg.len().saturating_sub(1)
    }
}

/// why: as RailOS, a group is measured from its first train, so a busy hour is not one long group. The next one starts from the last train of this one, so a close pair is never split and missed.
fn close_together<'m>(movements: &[&'m Movement], within_minutes: u32) -> Vec<Vec<&'m Movement>> {
    let within = f64::from(within_minutes);
    let mut groups = Vec::new();
    let mut group: Vec<&Movement> = Vec::new();
    let (mut first, mut last) = (0.0, 0.0);
    for &movement in movements {
        let minute = minute_of(movement.time);
        if !group.is_empty() && minute - first > within {
            let next = if minute - last > within {
                Vec::new()
            } else {
                group
                    .iter()
                    .copied()
                    .filter(|m| minute_of(m.time) == last)
                    .collect()
            };
            groups.push(std::mem::replace(&mut group, next));
            first = last;
        }
        if group.is_empty() {
            first = minute;
        }
        last = minute;
        group.push(movement);
    }
    if !group.is_empty() {
        groups.push(group);
    }
    groups
}

fn by_ref_then_run(a: &Working<'_>, b: &Working<'_>) -> Ordering {
    locale_compare(&a.service.reference, &b.service.reference).then(a.run.cmp(&b.run))
}

/// why: one run can come twice in a group, such as a pass and then an exit with the same name, and does not clash with itself.
fn one_for_each_run<'m, 'w, 'a>(
    group: &[&'m Movement],
    workings: &'w [Working<'a>],
) -> Vec<(&'m Movement, &'w Working<'a>)> {
    let mut first_of = IndexMap::new();
    for &movement in group {
        first_of.entry(movement.working).or_insert(movement);
    }
    let mut runs: Vec<_> = first_of
        .into_values()
        .filter_map(|movement| Some((movement, workings.get(movement.working)?)))
        .collect();
    runs.sort_by(|(_, a), (_, b)| by_ref_then_run(a, b));
    runs
}

/// why: A to Z, then AA, as RailOS counts them.
fn letter_of(mut count: usize) -> String {
    let mut letters = Vec::new();
    while count > 0 {
        let place = (count - 1) % 26;
        letters.push(char::from(b'A' + place as u8));
        count = (count - 1) / 26;
    }
    letters.iter().rev().collect()
}

#[derive(Clone, Copy)]
enum Side {
    Before,
    After,
}

/// why: sharing a line does not pass from train to train. As RailOS, each train without a letter gives a new one to every later train it shares with, even one that has a letter.
fn give_letters(
    group: &[(&Movement, &Working<'_>)],
    runs: &[RunMovements],
    side: Side,
) -> (usize, Vec<ClashTrain>) {
    let calls: Vec<IndexSet<&str>> = group
        .iter()
        .map(|(movement, _)| {
            let leg = runs
                .get(movement.working)
                .and_then(|run| run.legs.get(movement.leg));
            let beyond = leg.and_then(|leg| match side {
                Side::Before => leg.get(..movement.at),
                Side::After => leg.get(movement.at + 1..),
            });
            let mut calls: IndexSet<&str> =
                beyond.into_iter().flatten().map(String::as_str).collect();
            calls.swap_remove(movement.location.as_str());
            calls
        })
        .collect();
    let mut counts = vec![0; group.len()];
    let (mut count, mut largest) = (0, 0);
    for (i, own) in calls.iter().enumerate() {
        if counts.get(i) != Some(&0) {
            continue;
        }
        count += 1;
        let mut sharing = 0;
        for (j, (letter, other)) in counts.iter_mut().zip(&calls).enumerate().skip(i) {
            let shares = j > i && other.iter().any(|call| own.contains(call));
            if j == i || shares {
                *letter = count;
                sharing += 1;
            }
        }
        largest = largest.max(sharing);
    }
    let trains = group
        .iter()
        .zip(counts)
        .map(|((movement, working), count)| ClashTrain {
            reference: working.service.reference.clone(),
            run: working.run,
            time: minute_of(movement.time) * 60.0,
            letter: letter_of(count),
        })
        .collect();
    (largest, trains)
}

fn check(
    workings: &[Working<'_>],
    runs: &[RunMovements],
    side: Side,
    within_minutes: u32,
    platform_counts: &IndexMap<String, usize>,
) -> ClashCheck {
    // why: a train that arrived came from the calls before, and one that left goes on to those after.
    let mut in_order: Vec<&Movement> = runs
        .iter()
        .flat_map(|run| match side {
            Side::Before => &run.arrivals,
            Side::After => &run.departures,
        })
        .collect();
    in_order.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(Ordering::Equal));
    let rows = rows_by_location(
        in_order,
        |movement| &movement.location,
        platform_counts,
        |here, location, platforms| {
            close_together(here, within_minutes)
                .iter()
                .map(|group| one_for_each_run(group, workings))
                .filter(|group| group.len() > 1)
                .map(|group| {
                    let (largest, trains) = give_letters(&group, runs, side);
                    ClashRow {
                        location: location.to_owned(),
                        trains,
                        platforms,
                        full: largest >= platforms,
                    }
                })
                .collect()
        },
    );
    ClashCheck {
        within_minutes,
        rows,
    }
}

/// The arrivals, then the departures.
pub(super) fn find_clashes(
    workings: &[Working<'_>],
    name_of: &impl Fn(Option<Place<'_>>) -> Option<String>,
    platform_counts: &IndexMap<String, usize>,
    within: ClashRanges,
) -> (ClashCheck, ClashCheck) {
    let runs: Vec<RunMovements> = workings
        .iter()
        .enumerate()
        .map(|(at, working)| RunMovements::new(at, working, name_of))
        .collect();
    let check = |side, minutes| check(workings, &runs, side, minutes, platform_counts);
    (
        check(Side::Before, within.arrivals),
        check(Side::After, within.departures),
    )
}
