//! Which trains are at each place together, and when.

use indexmap::IndexMap;

use super::locale_compare;
use crate::timetable::{
    Action, Place, ServiceRef, SimTime, Working, WorkingEvent, event_end_time, starts_standing,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresentTrain {
    pub reference: ServiceRef,
    /// why: 0 is the service itself and 1 its first repeat.
    pub run: i64,
    pub remains_here: bool,
}

/// why: RailOS repeats its line for every minute. One row covers all the minutes with the same trains.
#[derive(Debug, Clone, PartialEq)]
pub struct OccupancyRow {
    pub location: String,
    pub from: SimTime,
    /// why: the last minute they are all there, so it equals `from` when they meet for one minute.
    pub to: SimTime,
    pub trains: Vec<PresentTrain>,
    /// why: 0 for a place with no name, or no track, where RailOS stars any two trains.
    pub platforms: usize,
    pub overfull: bool,
}

/// why: both ends are counted in whole minutes and included, as RailOS compares times.
struct Visit {
    /// Which working, among those being checked.
    working: usize,
    location: String,
    from: f64,
    to: f64,
    remains_here: bool,
}

/// why: kept as the web app counts it, so that no time in a file is too large.
pub(super) fn minute_of(time: SimTime) -> f64 {
    // why: adding nought turns a negative zero into the zero it is matched against.
    (time / 60.0).floor() + 0.0
}

struct RunVisits {
    working: usize,
    last_minute: f64,
    visits: Vec<Visit>,
    /// Which of the visits the train is still making.
    standing: Option<usize>,
}

impl RunVisits {
    fn standing_visit(&mut self) -> Option<&mut Visit> {
        self.visits.get_mut(self.standing?)
    }

    fn is_standing_at(&mut self, location: Option<&str>) -> bool {
        self.standing_visit()
            .is_some_and(|visit| location == Some(visit.location.as_str()))
    }

    fn arrive(&mut self, location: Option<&str>, at: f64) {
        // why: a service that takes over a train can book a stop where the train already stands.
        if self.is_standing_at(location) {
            self.wait(at);
            return;
        }
        self.standing = None;
        let Some(location) = location else {
            return;
        };
        self.standing = Some(self.visits.len());
        self.visits.push(Visit {
            working: self.working,
            location: location.to_owned(),
            from: at,
            to: at,
            remains_here: false,
        });
    }

    fn wait(&mut self, until: f64) {
        if let Some(visit) = self.standing_visit() {
            visit.to = until;
        }
    }

    fn depart(&mut self, location: &str, at: f64) {
        if !self.is_standing_at(Some(location)) {
            self.arrive(Some(location), at);
        }
        self.wait(at);
        self.standing = None;
    }

    fn pass_through(&mut self, location: Option<&str>, at: f64) {
        self.arrive(location, at);
        self.standing = None;
    }

    fn last_at(&mut self, location: Option<&str>) -> Option<&mut Visit> {
        self.visits
            .last_mut()
            .filter(|visit| location == Some(visit.location.as_str()))
    }

    /// why: the train is counted under its next service from that minute, so it must not be under this one too.
    fn hand_over(&mut self, location: Option<&str>, at: f64) {
        if let Some(last) = self.last_at(location) {
            last.to = at - 1.0;
        }
    }

    fn remain(&mut self, location: Option<&str>) {
        let last_minute = self.last_minute;
        if let Some(last) = self.last_at(location) {
            last.to = last_minute;
            last.remains_here = true;
        }
    }

    fn step(&mut self, run: &Working<'_>, event: &WorkingEvent<'_>, location: Option<&str>) {
        let minute = minute_of(event.time.unwrap_or(0.0));
        match event.action {
            Action::StartNew(_)
            | Action::StartFromSplit(_)
            | Action::StartNewService(_)
            | Action::StartNewShuttle(_)
            | Action::StartShuttle(_)
            | Action::StartFromShuttle(_) => {
                if starts_standing(run.service) {
                    self.arrive(location, minute);
                } else {
                    self.pass_through(location, minute);
                }
            }
            Action::Stop(_) => {
                let (Some(location), Some(times)) = (location, event.stop_times) else {
                    return;
                };
                if let Some(arrive) = times.arrive {
                    self.arrive(Some(location), minute_of(arrive));
                }
                if let Some(depart) = times.depart {
                    self.depart(location, minute_of(depart));
                }
            }
            Action::Pass(_) | Action::FinishExit(_) => self.pass_through(location, minute),
            Action::ChangeDirection(_)
            | Action::FrontSplit(_)
            | Action::RearSplit(_)
            | Action::JoinedBy(_)
            | Action::ChangeDescription(_)
            | Action::ChangeMaxSpeed(_) => self.wait(minute),
            Action::FinishNewService(_)
            | Action::FinishJoin(_)
            | Action::FinishToShuttle(_)
            | Action::FinishShuttleNewService(_) => self.hand_over(location, minute),
            Action::FinishRemainHere(_) => self.remain(location),
            // why: only the last run has no run to hand over to.
            Action::FinishShuttleRemainHere(_) if event.linked.is_some() => {
                self.hand_over(location, minute)
            }
            Action::FinishShuttleRemainHere(_) => self.remain(location),
        }
    }
}

/// why: a train may leave by any of several exits, and RailOS takes the first.
pub(super) fn place_of<'a>(event: &WorkingEvent<'a>) -> Option<Place<'a>> {
    match event.action {
        Action::FinishExit(finish) => finish.exits.first().copied().map(Place::Cell),
        _ => event.place,
    }
}

fn visits_of(
    working: usize,
    run: &Working<'_>,
    location_of: &impl Fn(Option<Place<'_>>) -> Option<String>,
    last_minute: f64,
) -> Vec<Visit> {
    let mut visits = RunVisits {
        working,
        last_minute,
        visits: Vec::new(),
        standing: None,
    };
    for event in &run.events {
        visits.step(run, event, location_of(place_of(event)).as_deref());
    }
    visits.visits.retain(|visit| visit.from <= visit.to);
    visits.visits
}

fn last_minute_of(workings: &[Working<'_>]) -> f64 {
    let last = workings
        .iter()
        .flat_map(|working| &working.events)
        .filter_map(event_end_time)
        .fold(0.0, f64::max);
    minute_of(last)
}

struct Stretch {
    from: f64,
    to: f64,
    trains: Vec<PresentTrain>,
}

/// why: one run can visit twice in a minute, such as a pass and then an exit with the same name.
fn trains_in(present: &[&Visit], workings: &[Working<'_>]) -> Vec<PresentTrain> {
    let by_working: IndexMap<usize, bool> = present
        .iter()
        .map(|visit| (visit.working, visit.remains_here))
        .collect();
    let mut trains: Vec<PresentTrain> = by_working
        .into_iter()
        .filter_map(|(at, remains_here)| {
            let working = workings.get(at)?;
            Some(PresentTrain {
                reference: working.service.reference.clone(),
                run: working.run,
                remains_here,
            })
        })
        .collect();
    trains.sort_by(|a, b| locale_compare(&a.reference, &b.reference).then(a.run.cmp(&b.run)));
    trains
}

/// why: who is there changes only when a train comes or goes, so walking those minutes alone keeps a long day quick.
fn stretches_of(visits: &[&Visit], workings: &[Working<'_>]) -> Vec<Stretch> {
    // why: arrivals are matched by the bits of a minute, which are equal for equal minutes.
    let mut arrivals: IndexMap<u64, Vec<&Visit>> = IndexMap::new();
    let mut changes = Vec::new();
    for &visit in visits {
        arrivals
            .entry(visit.from.to_bits())
            .or_default()
            .push(visit);
        changes.extend([visit.from, visit.to + 1.0]);
    }
    changes.sort_by(f64::total_cmp);
    changes.dedup();
    let mut stretches: Vec<Stretch> = Vec::new();
    let mut present: Vec<&Visit> = Vec::new();
    let ends = changes.iter().skip(1).copied().map(Some);
    for (&from, next) in changes.iter().zip(ends.chain([None])) {
        present.retain(|visit| visit.to >= from);
        present.extend(arrivals.get(&from.to_bits()).into_iter().flatten());
        let to = next.unwrap_or(from + 1.0) - 1.0;
        let trains = trains_in(&present, workings);
        match stretches.last_mut() {
            Some(previous) if previous.trains == trains => previous.to = to,
            _ => stretches.push(Stretch { from, to, trains }),
        }
    }
    stretches
}

/// why: trains that only stay put would fill the rest of the day, so RailOS reports them again only when another joins them.
fn worth_reporting(mut stretches: Vec<Stretch>) -> Vec<Stretch> {
    let mut reported = 0;
    stretches.retain(|stretch| {
        let trains = &stretch.trains;
        if trains.len() < 2 {
            return false;
        }
        let staying = trains.iter().filter(|train| train.remains_here).count();
        if staying == trains.len() && staying == reported {
            return false;
        }
        reported = staying;
        true
    });
    stretches
}

/// The rows for each place, the places in alphabetical order.
pub(super) fn rows_by_location<T, Row>(
    items: Vec<T>,
    location_of: impl Fn(&T) -> &str,
    platform_counts: &IndexMap<String, usize>,
    rows_at: impl Fn(&[T], &str, usize) -> Vec<Row>,
) -> Vec<Row> {
    let mut places: IndexMap<String, Vec<T>> = IndexMap::new();
    for item in items {
        let location = location_of(&item).to_owned();
        places.entry(location).or_default().push(item);
    }
    places.sort_by(|a, _, b, _| locale_compare(a, b));
    places
        .iter()
        .flat_map(|(location, here)| {
            let platforms = platform_counts.get(location).copied().unwrap_or(0);
            rows_at(here, location, platforms)
        })
        .collect()
}

pub(super) fn crowded_stretches(
    workings: &[Working<'_>],
    location_of: &impl Fn(Option<Place<'_>>) -> Option<String>,
    platform_counts: &IndexMap<String, usize>,
) -> Vec<OccupancyRow> {
    let last_minute = last_minute_of(workings);
    let visits: Vec<Visit> = workings
        .iter()
        .enumerate()
        .flat_map(|(at, working)| visits_of(at, working, location_of, last_minute))
        .collect();
    rows_by_location(
        visits.iter().collect(),
        |visit| &visit.location,
        platform_counts,
        |here, location, platforms| {
            worth_reporting(stretches_of(here, workings))
                .into_iter()
                .map(|Stretch { from, to, trains }| OccupancyRow {
                    location: location.to_owned(),
                    from: from * 60.0,
                    to: to * 60.0,
                    overfull: trains.len() > platforms,
                    trains,
                    platforms,
                })
                .collect()
        },
    )
}
