//! Every run of every service, with the times, places and links the signaller sees.

use std::rc::Rc;

use indexmap::IndexMap;

use super::repeats::{repeat_headcode, repeat_offset};
use super::service_refs::headcode_of;
use super::stop_times::{StopTimes, read_stop_times};
use super::time::SimTime;
use super::types::{Action, Cell, Service, Timetable, action_time};

/// why: a stop is known by its name, and a train that starts or leaves elsewhere only by its cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place<'a> {
    Name(&'a str),
    Cell(Cell),
}

/// why: a shuttle's links lead to another run, so the reference alone does not say which train is meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedRun<'a> {
    pub reference: &'a str,
    pub run: i64,
    pub headcode: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkingEvent<'a> {
    pub action: &'a Action,
    pub action_index: usize,
    /// why: nothing only for `finishRemainHere`, which has none, and a stop still without one.
    pub time: Option<SimTime>,
    /// why: nothing for an action that is not a stop.
    pub stop_times: Option<StopTimes>,
    /// why: nothing when a train may leave by any of several exits, or nothing says where it came from.
    pub place: Option<Place<'a>>,
    /// why: the train this one comes from, becomes, joins or divides into, in that run.
    pub linked: Option<LinkedRun<'a>>,
}

/// why: a stop holds the train until its departure, so that is when it ends.
pub fn event_end_time(event: &WorkingEvent<'_>) -> Option<SimTime> {
    event.stop_times.and_then(|t| t.depart).or(event.time)
}

/// why: one run of one service, with the times and headcodes the signaller sees rather than those of the first run.
#[derive(Debug, Clone, PartialEq)]
pub struct Working<'a> {
    pub service: &'a Service,
    /// why: 0 is the service itself and 1 its first repeat, as `repeat_offset` counts them.
    pub run: i64,
    pub headcode: String,
    pub events: Vec<WorkingEvent<'a>>,
}

/// Where each reference's first service is stored.
type PlacesByRef<'a> = IndexMap<&'a str, usize>;

fn last_run_of(service: Option<&Service>) -> i64 {
    service.and_then(|s| s.repeat).map_or(0, |r| r.count)
}

struct Services<'a> {
    list: &'a [Service],
    by_ref: PlacesByRef<'a>,
}

impl<'a> Services<'a> {
    fn new(list: &'a [Service]) -> Self {
        let mut by_ref = PlacesByRef::new();
        for (at, service) in list.iter().enumerate() {
            by_ref.entry(&service.reference).or_insert(at);
        }
        Self { list, by_ref }
    }

    fn get(&self, reference: &str) -> Option<&'a Service> {
        self.list.get(*self.by_ref.get(reference)?)
    }
}

/// why: a shuttle's two services take turns, so each run starts from the other's run before and finishes into its run after.
fn read_link<'a>(
    action: &'a Action,
    run: i64,
    last_run: i64,
    services: &Services<'_>,
) -> Option<(&'a str, i64)> {
    match action {
        Action::StartNew(_)
        | Action::Stop(_)
        | Action::Pass(_)
        | Action::ChangeDirection(_)
        | Action::ChangeDescription(_)
        | Action::ChangeMaxSpeed(_)
        | Action::FinishRemainHere(_)
        | Action::FinishExit(_) => None,
        Action::StartFromSplit(a) => Some((&a.from_ref, run)),
        Action::StartNewService(a) => Some((&a.from_ref, run)),
        Action::StartNewShuttle(a) => (run != 0).then(|| (a.other_ref.as_str(), run - 1)),
        Action::StartShuttle(a) if run == 0 => Some((&a.from_ref, 0)),
        Action::StartShuttle(a) => Some((&a.other_ref, run - 1)),
        Action::StartFromShuttle(a) => Some((&a.from_ref, last_run_of(services.get(&a.from_ref)))),
        Action::FrontSplit(a) | Action::RearSplit(a) => Some((&a.new_ref, run)),
        Action::JoinedBy(a) => Some((&a.other_ref, run)),
        Action::FinishNewService(a) => Some((&a.next_ref, run)),
        Action::FinishJoin(a) => Some((&a.other_ref, run)),
        Action::FinishToShuttle(a) => Some((&a.next_ref, 0)),
        Action::FinishShuttleRemainHere(a) => {
            (run != last_run).then(|| (a.other_ref.as_str(), run + 1))
        }
        Action::FinishShuttleNewService(a) if run == last_run => Some((&a.next_ref, 0)),
        Action::FinishShuttleNewService(a) => Some((&a.other_ref, run + 1)),
    }
}

fn linked_run<'a>(
    action: &'a Action,
    run: i64,
    last_run: i64,
    services: &Services<'_>,
) -> Option<LinkedRun<'a>> {
    let (reference, run) = read_link(action, run, last_run, services)?;
    let headcode = match services.get(reference) {
        Some(service) => repeat_headcode(service, run),
        None => headcode_of(reference).to_owned(),
    };
    Some(LinkedRun {
        reference,
        run,
        headcode,
    })
}

/// The service an action turns the train, or part of it, into.
fn formed_ref(action: &Action) -> Option<&str> {
    match action {
        Action::FrontSplit(a) | Action::RearSplit(a) => Some(&a.new_ref),
        Action::FinishNewService(a) => Some(&a.next_ref),
        Action::FinishToShuttle(a) => Some(&a.next_ref),
        Action::FinishShuttleNewService(a) => Some(&a.next_ref),
        _ => None,
    }
}

fn from_ref(start: &Action) -> Option<&str> {
    match start {
        Action::StartFromSplit(a) => Some(&a.from_ref),
        Action::StartNewService(a) => Some(&a.from_ref),
        Action::StartShuttle(a) => Some(&a.from_ref),
        Action::StartFromShuttle(a) => Some(&a.from_ref),
        _ => None,
    }
}

#[derive(Default)]
struct Course<'a> {
    places: Vec<Option<Place<'a>>>,
    stop_times: Vec<Option<StopTimes>>,
}

/// why: many actions name no place, and a service can take over a train without naming a stop, so the place is followed back through the services before it. Whether a lone time is an arrival depends on that place, so the two are read together.
struct CourseReader<'s, 'a> {
    services: &'s Services<'a>,
    /// By where the service is stored.
    found: IndexMap<usize, Rc<Course<'a>>>,
}

impl<'a> CourseReader<'_, 'a> {
    fn course_of(&mut self, at: usize) -> Rc<Course<'a>> {
        // why: a train can pass through thousands of services, too many to follow by recursion.
        let mut unread = Vec::new();
        let mut next = Some(at);
        while let Some(at) = next {
            if self.found.contains_key(&at) {
                break;
            }
            // why: two services that each take over from the other would be followed for ever.
            self.found.insert(at, Rc::default());
            unread.push(at);
            next = self.previous(at);
        }
        for at in unread.into_iter().rev() {
            if let Some(service) = self.services.list.get(at) {
                let taken_over_at = self.handed_over(at, service);
                self.found
                    .insert(at, Rc::new(read_course(service, taken_over_at)));
            }
        }
        self.found.get(&at).map(Rc::clone).unwrap_or_default()
    }

    /// Where the service that `at` takes over from is stored.
    fn previous(&self, at: usize) -> Option<usize> {
        let start = self.services.list.get(at)?.actions.first()?;
        self.services.by_ref.get(from_ref(start)?).copied()
    }

    fn handed_over(&self, at: usize, to: &Service) -> Option<Place<'a>> {
        let previous_at = self.previous(at)?;
        let previous = self.services.list.get(previous_at)?;
        let left = previous
            .actions
            .iter()
            .position(|a| formed_ref(a) == Some(&to.reference))?;
        *self.found.get(&previous_at)?.places.get(left)?
    }
}

fn read_course<'a>(service: &'a Service, taken_over_at: Option<Place<'a>>) -> Course<'a> {
    let station = match taken_over_at {
        Some(Place::Name(name)) => Some(name),
        _ => None,
    };
    let stop_times = read_stop_times(service, station);
    // why: a first stop the train is standing at says more than a cell does.
    let mut at = station
        .map(Place::Name)
        .or_else(|| start_of(service, &stop_times))
        .or(taken_over_at);
    let places = service
        .actions
        .iter()
        .map(|action| match action {
            Action::Pass(pass) => Some(Place::Name(&pass.location)),
            Action::FinishExit(finish) => match finish.exits.as_slice() {
                [exit] => Some(Place::Cell(*exit)),
                _ => None,
            },
            Action::Stop(stop) => {
                at = Some(Place::Name(&stop.location));
                at
            }
            _ => at,
        })
        .collect();
    Course { places, stop_times }
}

fn start_of<'a>(service: &'a Service, stop_times: &[Option<StopTimes>]) -> Option<Place<'a>> {
    let first_stop =
        service
            .actions
            .iter()
            .zip(stop_times)
            .find_map(|(action, times)| match action {
                Action::Stop(stop) => Some((stop, *times)),
                _ => None,
            });
    // why: a train that only leaves its first stop was already standing there.
    if let Some((stop, Some(StopTimes { arrive: None, .. }))) = first_stop {
        return Some(Place::Name(&stop.location));
    }
    match service.actions.first()? {
        Action::StartNew(start) => Some(Place::Cell(start.rear)),
        Action::StartNewShuttle(start) => Some(Place::Cell(start.rear)),
        _ => None,
    }
}

fn working_of<'a>(
    service: &'a Service,
    run: i64,
    services: &Services<'_>,
    course: &Course<'a>,
) -> Working<'a> {
    let offset = repeat_offset(service, run);
    let later = |time: Option<SimTime>| time.map(|time| time + offset);
    let last_run = last_run_of(Some(service));
    Working {
        service,
        run,
        headcode: repeat_headcode(service, run),
        events: service
            .actions
            .iter()
            .zip(course.places.iter().zip(&course.stop_times))
            .enumerate()
            .map(|(action_index, (action, (&place, times)))| WorkingEvent {
                action,
                action_index,
                time: later(action_time(action)),
                stop_times: times.map(|times| StopTimes {
                    arrive: later(times.arrive),
                    depart: later(times.depart),
                }),
                place,
                linked: linked_run(action, run, last_run, services),
            })
            .collect(),
    }
}

/// why: every list and check made from a timetable needs its repeats written out, so they share one reading of times, places and links.
pub fn workings_of(timetable: &Timetable) -> Vec<Working<'_>> {
    let services = Services::new(&timetable.services);
    let mut reader = CourseReader {
        services: &services,
        found: IndexMap::new(),
    };
    let mut workings = Vec::new();
    for (at, service) in timetable.services.iter().enumerate() {
        let course = reader.course_of(at);
        workings.extend(
            (0..=last_run_of(Some(service)))
                .map(|run| working_of(service, run, &services, &course)),
        );
    }
    workings
}
