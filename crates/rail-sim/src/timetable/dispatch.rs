//! Puts each due service on the railway, and says which come in next.

use indexmap::IndexMap;
use rail_core::timetable::{
    Action, Cell, Service, SimTime, Timetable, TrainSpec, repeat_headcode, repeat_offset,
};
use rail_core::track::TrackKind;

use super::rows::working_timetable_rows;
use super::working::warning_mark;
use crate::context::{Reader, RunnerContext};
use crate::graph::{RailGraph, Seg, node_at, occ_key_of, place_name};
use crate::log::LineMark;
use crate::occupancy::{fouled_key, held_by, lies_against, next_seg};
use crate::route_lock::locked_holder;
use crate::routes::release_under;
use crate::service_index::ServiceIndex;
use crate::trains::{safe_entry_speed, segs_occupied, start_position, train_from_spec};
use crate::types::{
    Route, RunStatus, ServiceRun, SignallerOrder, SimState, Train, TrainControl, TrainId,
    TrainStatus, TrainWorking, WaitReason,
};
use crate::view_types::{ExitArrivalView, UpcomingTrainView};

/// The first action of a service that creates its train.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewTrainStart {
    pub time: SimTime,
    pub rear: Cell,
    pub front: Cell,
    pub warning: bool,
    pub signaller_control: bool,
}

impl NewTrainStart {
    pub fn of(service: &Service) -> Option<Self> {
        match service.actions.first()? {
            Action::StartNew(a) => Some(Self {
                time: a.time,
                rear: a.rear,
                front: a.front,
                warning: a.warning == Some(true),
                signaller_control: a.signaller_control == Some(true),
            }),
            Action::StartNewShuttle(a) => Some(Self {
                time: a.time,
                rear: a.rear,
                front: a.front,
                warning: a.warning == Some(true),
                signaller_control: false,
            }),
            _ => None,
        }
    }
}

pub fn expand_runs(timetable: &Timetable) -> Vec<ServiceRun> {
    let runs_of = |service: &Service| {
        // why: a shuttle re-uses the one train, so only its first repeat is introduced.
        let count = match service.actions.first() {
            Some(Action::StartNewShuttle(_)) => 1,
            Some(Action::StartNew(_)) => 1 + service.repeat.map_or(0, |r| r.count),
            _ => 0,
        };
        let reference = service.reference.clone();
        (0..count).map(move |repeat| ServiceRun {
            service: reference.clone(),
            repeat,
            status: RunStatus::Pending,
            blocked_reported: false,
            train_id: None,
        })
    };
    timetable.services.iter().flat_map(runs_of).collect()
}

/// Precomputes when each run in `runs` is due, in the same order.
///
/// why: kept off `SimState`, so `dispatch_due` skips runs not yet due without
/// looking up each service every step, while a resumed session builds it afresh.
pub fn run_due(runs: &[ServiceRun], services: &ServiceIndex) -> Vec<SimTime> {
    runs.iter()
        .map(|run| {
            let Some(service) = services.get(&run.service) else {
                return f64::INFINITY;
            };
            let Some(start) = NewTrainStart::of(service) else {
                return f64::INFINITY;
            };
            start.time + repeat_offset(service, run.repeat)
        })
        .collect()
}

pub fn dispatch_due(ctx: &mut RunnerContext<'_>) {
    let services = ctx.services;
    let mut dues = ctx.run_due.iter();
    // why: taken out while a run is changed along with the rest of the state. Nothing below reads them.
    let mut runs = std::mem::take(&mut ctx.state.runs);
    for run in &mut runs {
        let due = dues.next().copied();
        if run.status != RunStatus::Pending || due.is_some_and(|due| ctx.state.time < due) {
            continue;
        }
        let Some(service) = services.get(&run.service) else {
            continue;
        };
        let Some(start) = NewTrainStart::of(service) else {
            continue;
        };
        if ctx.state.time < start.time + repeat_offset(service, run.repeat) {
            continue;
        }
        dispatch(ctx, run, service, start);
    }
    ctx.state.runs = runs;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entrant<'a> {
    pub run: &'a ServiceRun,
    pub service: &'a Service,
    pub start: NewTrainStart,
    pub due: SimTime,
}

/// why: `None` once a run has started, and for one whose service creates no train.
fn pending_entrant<'a>(reader: Reader<'a>, run: &'a ServiceRun) -> Option<Entrant<'a>> {
    if run.status != RunStatus::Pending {
        return None;
    }
    let service = reader.services.get(&run.service)?;
    let start = NewTrainStart::of(service)?;
    let due = start.time + repeat_offset(service, run.repeat);
    Some(Entrant {
        run,
        service,
        start,
        due,
    })
}

/// why: a run that is due but still pending is held because its entry is occupied, and stays the next one in.
pub fn next_entrants<'a>(reader: Reader<'a>) -> Vec<Entrant<'a>> {
    let mut next: IndexMap<Cell, Entrant<'a>> = IndexMap::new();
    for run in &reader.state.runs {
        let Some(entrant) = pending_entrant(reader, run) else {
            continue;
        };
        let rear = node_at(reader.graph, entrant.start.rear);
        if !rear.is_some_and(|rear| reader.graph[rear].kind == TrackKind::Exit) {
            continue;
        }
        if next
            .get(&entrant.start.rear)
            .is_some_and(|now| now.due <= entrant.due)
        {
            continue;
        }
        next.insert(entrant.start.rear, entrant);
    }
    next.into_values().collect()
}

/// why: as many as the operate panel has room for without a scroll bar of their own.
const UPCOMING_LIMIT: usize = 8;

pub fn upcoming_trains(reader: Reader<'_>) -> Vec<UpcomingTrainView> {
    let mut entrants: Vec<Entrant<'_>> = reader
        .state
        .runs
        .iter()
        .filter_map(|run| pending_entrant(reader, run))
        .collect();
    entrants.sort_by(|a, b| a.due.total_cmp(&b.due));
    entrants
        .into_iter()
        .filter_map(|entrant| {
            let rear = node_at(reader.graph, entrant.start.rear)?;
            Some((entrant, &reader.graph[rear]))
        })
        .take(UPCOMING_LIMIT)
        .map(|(entrant, rear)| UpcomingTrainView {
            service_ref: entrant.run.service.clone(),
            repeat: entrant.run.repeat,
            headcode: repeat_headcode(entrant.service, entrant.run.repeat),
            description: entrant.service.description.clone().unwrap_or_default(),
            due: entrant.due,
            gx: entrant.start.rear.gx,
            gy: entrant.start.rear.gy,
            from: place_name(rear),
            rows: working_timetable_rows(reader.services, &entrant.run.service, entrant.run.repeat),
        })
        .collect()
}

pub fn next_exit_arrivals(entrants: &[Entrant<'_>]) -> Vec<ExitArrivalView> {
    let arrival = |entrant: &Entrant<'_>| ExitArrivalView {
        gx: entrant.start.rear.gx,
        gy: entrant.start.rear.gy,
        headcode: repeat_headcode(entrant.service, entrant.run.repeat),
        description: entrant.service.description.clone().unwrap_or_default(),
        due: entrant.due,
    };
    entrants.iter().map(arrival).collect()
}

/// why: a route admits a train only where the cells they share are the route's
/// own start, in order, as when it is set from the exit the train enters by.
/// Anywhere else the train would hold that route's rails from the middle or
/// the wrong end, so the signals along it drop in front of the train it was
/// set for, and the rails behind the new train stay locked.
fn route_admits(graph: &RailGraph, route: &Route, segs: &[Seg]) -> bool {
    let held = held_by(graph, &route.segs);
    if segs
        .iter()
        .any(|&seg| fouled_key(graph, &held, seg).is_some())
    {
        return false;
    }
    let shared = segs.iter().filter(|&&seg| held.has(occ_key_of(graph, seg)));
    shared
        .enumerate()
        .all(|(i, seg)| route.segs.get(i) == Some(seg))
}

fn start_held_by_route(graph: &RailGraph, state: &SimState, segs: &[Seg]) -> bool {
    let pending = state.pending.iter().map(|pending| &pending.route);
    let mut routes = state.routes.iter().chain(pending);
    routes.any(|route| !route_admits(graph, route, segs))
}

/// why: a train coming in also needs the first cell inside, because it does not
/// look out for a train standing there or for points set against it.
fn start_blocked(graph: &RailGraph, state: &SimState, segs: &[Seg]) -> Option<&'static str> {
    let lead = segs
        .last()
        .filter(|lead| graph[lead.node].kind == TrackKind::Exit);
    let inside = lead.and_then(|&lead| next_seg(graph, &state.lies, lead));
    let needed: Vec<Seg> = segs.iter().copied().chain(inside).collect();
    if segs_occupied(graph, &state.trains, &needed, None) {
        return Some("its start position is occupied");
    }
    if needed
        .iter()
        .any(|&seg| locked_holder(graph, state, seg).is_some())
    {
        return Some("its start is on locked track");
    }
    if needed
        .iter()
        .any(|&seg| lies_against(graph, &state.lies, seg))
    {
        return Some("the points there are set against it");
    }
    None
}

fn report_blocked(ctx: &mut RunnerContext<'_>, run: &mut ServiceRun, headcode: &str, why: &str) {
    if run.blocked_reported {
        return;
    }
    ctx.log.warning_on_screen(
        ctx.state.time,
        format!("{headcode} is unable to start: {why}."),
    );
    run.blocked_reported = true;
}

pub const fn starting_under_signaller(order: SignallerOrder) -> TrainControl {
    TrainControl::Signaller {
        order,
        restore_location: None,
        allowed_red_signal_node: None,
    }
}

/// why: not yet anywhere on the railway. Whoever makes it gives it a position.
pub fn train_for_run(
    id: TrainId,
    run: &ServiceRun,
    service: &Service,
    spec: &TrainSpec,
    time: SimTime,
) -> Train {
    train_from_spec(
        id,
        repeat_headcode(service, run.repeat),
        service.description.clone().unwrap_or_default(),
        spec,
        TrainWorking {
            service: run.service.clone(),
            repeat: run.repeat,
            index: 1,
            at: None,
            arrived_at: None,
            last_action_at: time,
            release_at: None,
            extra_dwell: 0.0,
            held_reported: false,
            done: false,
        },
    )
}

fn dispatch(
    ctx: &mut RunnerContext<'_>,
    run: &mut ServiceRun,
    service: &Service,
    start: NewTrainStart,
) {
    let graph = ctx.graph;
    let position = start_position(graph, &ctx.state.lies, start.rear, start.front);
    let (Some(position), Some(spec)) = (position, &service.train) else {
        let headcode = repeat_headcode(service, run.repeat);
        ctx.log.error(
            ctx.state.time,
            format!("{headcode} cannot be placed at its start position."),
        );
        run.status = RunStatus::Done;
        return;
    };
    let blocked = start_blocked(graph, ctx.state, &position.segs).or_else(|| {
        start_held_by_route(graph, ctx.state, &position.segs)
            .then_some("a route is set against its start")
    });
    if let Some(why) = blocked {
        report_blocked(ctx, run, &repeat_headcode(service, run.repeat), why);
        return;
    }
    let state = &mut *ctx.state;
    let id = TrainId(state.next_train_id);
    state.next_train_id += 1;
    let mut train = train_for_run(id, run, service, spec, state.time);
    train.segs = position.segs;
    train.front_m = position.front_m;
    state.trains.push(train);
    release_under(state, id);
    run.status = RunStatus::Running;
    run.train_id = Some(id);
    introduce(ctx, id, start);
}

fn introduce(ctx: &mut RunnerContext<'_>, id: TrainId, start: NewTrainStart) {
    let graph = ctx.graph;
    let mark = warning_mark(start.warning);
    let train = &ctx.state.trains[id];
    let (Some(rear), Some(front)) = (train.segs.first(), train.segs.last()) else {
        unreachable!("{} was introduced with no segments", train.headcode);
    };
    let (rear, front) = (&graph[rear.node], &graph[front.node]);
    let enters = rear.kind == TrackKind::Exit;
    let text = if enters {
        let speed = safe_entry_speed(graph, ctx.state, train);
        let train = &mut ctx.state.trains[id];
        train.speed = speed;
        train.status = if speed > 0.0 {
            TrainStatus::Running
        } else {
            TrainStatus::Waiting
        };
        format!("{} entered railway at {}", train.headcode, place_name(rear))
    } else {
        let train = &mut ctx.state.trains[id];
        train.speed = 0.0;
        train.status = TrainStatus::Dwelling;
        train.working.at.clone_from(&front.location);
        format!("{} created at {}", train.headcode, place_name(front))
    };
    ctx.info(text, mark);
    if !start.signaller_control {
        return;
    }
    let train = &mut ctx.state.trains[id];
    if enters {
        train.control = starting_under_signaller(SignallerOrder::Move);
        if train.speed <= 0.0 {
            train.status = TrainStatus::Waiting;
            train.wait = None;
        }
    } else {
        train.control = starting_under_signaller(SignallerOrder::Stop);
        train.speed = 0.0;
        train.status = TrainStatus::Waiting;
        train.wait = Some(WaitReason::Signaller);
    }
    let text = format!("{} started under signaller control", train.headcode);
    ctx.info(text, LineMark::None);
}
