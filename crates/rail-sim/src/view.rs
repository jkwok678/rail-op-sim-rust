//! Builds what the page shows from the state, and tells which parts of it have changed.

use rail_core::timetable::headcode_of;
use rail_core::track::Subtype;

use crate::actions_due::actions_due;
use crate::calling_on::calling_on_matches;
use crate::context::Reader;
use crate::control::{available_follow_on_service, can_restore_timetable, train_just_ahead};
use crate::delays::whole_minutes;
use crate::failures::{failure_kind, has_failed, repair_band};
use crate::graph::{NodeId, PerNode, RailGraph, RailIndex, Seg};
use crate::lateness::scoring_basis;
use crate::timetable::{
    has_arrived, next_action_text, next_entrants, next_exit_arrivals, upcoming_trains,
};
use crate::trains::train_spans;
use crate::types::{
    BarrierState, CrossingState, Failure, MaxLateness, Route, RunStatus, ScoringBasis, SimState,
    Train, TrainControl,
};
use crate::view_types::{
    ActionDueView, DisruptionsView, ExitArrivalView, FailureView, LevelCrossingView,
    LockedRouteView, PendingRouteView, PointsView, RouteView, SignalView, SignallerMode, SimView,
    SimViewChanges, TrainView, ViewSeg,
};

fn view_seg(graph: &RailGraph, seg: Seg, from: f64, to: f64) -> ViewSeg {
    let cell = graph[seg.node].cell;
    ViewSeg {
        gx: cell.gx,
        gy: cell.gy,
        entry: seg.entry,
        exit: seg.exit,
        from,
        to,
    }
}

fn whole_segs(graph: &RailGraph, segs: &[Seg]) -> Vec<ViewSeg> {
    let segs = segs.iter();
    segs.map(|&seg| view_seg(graph, seg, 0.0, 1.0)).collect()
}

/// why: the headcode already counts the repeat, so only what comes before it is missing.
fn long_service_ref(train: &Train) -> Option<String> {
    let service = &train.working.service;
    let prefix = service.strip_suffix(headcode_of(service))?;
    (!prefix.is_empty()).then(|| format!("{prefix}{}", train.headcode))
}

fn can_look_to_join(train: &Train) -> bool {
    train.speed <= 0.0 && matches!(train.control, TrainControl::Signaller { .. })
}

fn build_train(reader: Reader<'_>, train: &Train, calling_on_allowed: bool) -> TrainView {
    let Reader {
        graph,
        state,
        services,
    } = reader;
    let random_delay_mins = whole_minutes(train.delay_s);
    TrainView {
        id: train.id,
        headcode: train.headcode.clone(),
        long_service_ref: long_service_ref(train),
        description: train.description.clone(),
        status: train.status,
        wait: train.wait,
        speed_kmh: train.speed * 3.6,
        segs: train_spans(graph, train)
            .into_iter()
            .map(|span| view_seg(graph, span.seg, span.from, span.to))
            .collect(),
        next: next_action_text(reader, train),
        timetable_index: train.working.index,
        arrived: has_arrived(reader, train),
        working_done: train.working.done,
        signaller_control: matches!(train.control, TrainControl::Signaller { .. }),
        signaller_mode: match train.control {
            TrainControl::Signaller { order, .. } => order.into(),
            TrainControl::Timetable => SignallerMode::Stop,
        },
        can_restore_timetable: can_restore_timetable(graph, train).is_ok(),
        follow_on_service_ref: available_follow_on_service(services, train)
            .map(|candidate| candidate.next_ref),
        reminder: train.reminder.clone(),
        calling_on_allowed,
        random_delay_mins: (random_delay_mins > 0.0).then_some(random_delay_mins),
        failed: train.failed,
        train_ahead: can_look_to_join(train) && train_just_ahead(graph, state, train).is_some(),
    }
}

fn build_signals(graph: &RailGraph, state: &SimState) -> Vec<SignalView> {
    let nodes = graph.nodes.0.iter();
    nodes
        .filter_map(|n| match n.subtype {
            Subtype::Signal(subtype) => Some(SignalView {
                gx: n.cell.gx,
                gy: n.cell.gy,
                subtype,
                aspect: state.aspects[n.id],
                aspects: n.signal_aspects,
                calling_on: state.calling_on_signals.contains(&n.id),
                failed: has_failed(state, n.id),
            }),
            _ => None,
        })
        .collect()
}

fn build_points(graph: &RailGraph, state: &SimState) -> Vec<PointsView> {
    let nodes = graph.nodes.0.iter();
    nodes
        .filter_map(|n| {
            let Subtype::Switch(subtype) = n.subtype else {
                return None;
            };
            let rail = n.rails.get(usize::try_from(state.lies[n.id].0).ok()?)?;
            Some(PointsView {
                gx: n.cell.gx,
                gy: n.cell.gy,
                subtype,
                a: rail.a,
                b: rail.b,
            })
        })
        .collect()
}

fn build_level_crossings(graph: &RailGraph, state: &SimState) -> Vec<LevelCrossingView> {
    let crossings = graph.crossings.iter().zip(&state.crossings);
    crossings
        .filter_map(|(lc, crossing)| {
            let Subtype::Straight(subtype) = graph[*lc.nodes.first()?].subtype else {
                return None;
            };
            Some(LevelCrossingView {
                subtype,
                cells: lc.nodes.iter().map(|&id| graph[id].cell).collect(),
                barriers: crossing.barriers,
                manual: crossing.manual,
                // why: the warning is only worked out while the barriers are down, so it outlives them.
                forgotten: crossing.barriers == BarrierState::Down && crossing.warned,
            })
        })
        .collect()
}

fn build_routes(graph: &RailGraph, state: &SimState) -> Vec<RouteView> {
    let routes = state.routes.iter();
    routes
        .map(|route| RouteView {
            id: route.id.clone(),
            kind: route.kind,
            segs: whole_segs(graph, &route.segs),
        })
        .collect()
}

fn build_locked_routes(graph: &RailGraph, state: &SimState) -> Vec<LockedRouteView> {
    let locks = state.locked_routes.iter();
    locks
        .map(|lock| LockedRouteView {
            id: lock.route.id.clone(),
            segs: whole_segs(graph, &lock.route.segs),
            release_at: lock.release_at,
        })
        .collect()
}

fn build_pending_route(graph: &RailGraph, state: &SimState) -> Option<PendingRouteView> {
    let route = pending_route(state)?;
    Some(PendingRouteView {
        kind: route.kind,
        segs: whole_segs(graph, &route.segs),
    })
}

fn pending_route(state: &SimState) -> Option<&Route> {
    state.pending.as_ref().map(|pending| &pending.route)
}

fn build_disruptions(state: &SimState) -> DisruptionsView {
    DisruptionsView {
        delays: state.delay_mode,
        train_failure_hours: state.train_failure_hours,
        failures: state.failure_mode,
    }
}

fn build_failures(graph: &RailGraph, state: &SimState) -> Vec<FailureView> {
    let failures = state.failures.iter();
    failures
        .filter_map(|failure| {
            let node = &graph[failure.node];
            Some(FailureView {
                gx: node.cell.gx,
                gy: node.cell.gy,
                kind: failure_kind(node)?,
                repair: repair_band(failure, state.time),
            })
        })
        .collect()
}

fn build_trains(reader: Reader<'_>) -> Vec<TrainView> {
    let callable = calling_on_matches(reader.graph, reader.state, reader.services);
    let trains = reader.state.trains.iter();
    trains
        .map(|train| build_train(reader, train, callable.contains_key(&train.id)))
        .collect()
}

pub fn build_view(reader: Reader<'_>, max_lateness: &MaxLateness) -> SimView {
    let Reader { graph, state, .. } = reader;
    let entrants = next_entrants(reader);
    SimView {
        time: state.time,
        run: state.run,
        speed: state.speed,
        message: state.messages.first().cloned(),
        trains: build_trains(reader),
        counters: state.counters.clone(),
        signals: build_signals(graph, state),
        points: build_points(graph, state),
        level_crossings: build_level_crossings(graph, state),
        routes: build_routes(graph, state),
        locked_routes: build_locked_routes(graph, state),
        pending_route: build_pending_route(graph, state),
        arrivals: next_exit_arrivals(&entrants),
        upcoming: upcoming_trains(reader),
        actions_due: actions_due(reader, &entrants),
        scoring: scoring_basis(reader, max_lateness),
        disruptions: build_disruptions(state),
        failures: build_failures(graph, state),
    }
}

/// Enough of a route to tell when the track it holds changes.
///
/// why: a route loses segments from its rear as a train clears them, and from either end or the middle when cut, so its length alone does not say which are left. Its ends do.
#[derive(Debug, Clone, PartialEq)]
struct RouteShape {
    id: String,
    len: usize,
    rear: Option<Seg>,
    front: Option<Seg>,
}

impl RouteShape {
    fn of(route: &Route) -> Self {
        Self {
            id: route.id.clone(),
            len: route.segs.len(),
            rear: route.segs.first().copied(),
            front: route.segs.last().copied(),
        }
    }
}

/// The few values each steady section of the view is built from, as they were
/// when it was last sent.
///
/// why: comparing these is much cheaper than building each section to compare.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewChangeTracker {
    aspects: PerNode<i32>,
    calling_on_signals: Vec<NodeId>,
    failed: Vec<Failure>,
    lies: PerNode<RailIndex>,
    crossings: Vec<CrossingState>,
    routes: Vec<RouteShape>,
    locked_routes: Vec<(RouteShape, f64)>,
    pending: Option<Route>,
    arrivals: Vec<ExitArrivalView>,
    // why: a run never goes back to pending, so the count alone says whether the list has changed.
    pending_runs: usize,
    actions_due: Vec<ActionDueView>,
    scoring: ScoringBasis,
    disruptions: DisruptionsView,
    failures: Vec<FailureView>,
}

/// Whether a value differs from the last, which it then replaces.
fn changed<T: Clone + PartialEq>(last: &mut T, now: &T) -> bool {
    let differs = last != now;
    if differs {
        last.clone_from(now);
    }
    differs
}

fn route_shapes(state: &SimState) -> Vec<RouteShape> {
    state.routes.iter().map(RouteShape::of).collect()
}

fn lock_shapes(state: &SimState) -> Vec<(RouteShape, f64)> {
    let locks = state.locked_routes.iter();
    locks
        .map(|lock| (RouteShape::of(&lock.route), lock.release_at))
        .collect()
}

fn pending_runs_count(state: &SimState) -> usize {
    state
        .runs
        .iter()
        .filter(|run| run.status == RunStatus::Pending)
        .count()
}

impl ViewChangeTracker {
    /// Starts from the present, so that only what changes from here on is sent.
    pub fn new(reader: Reader<'_>, max_lateness: &MaxLateness) -> Self {
        let Reader { graph, state, .. } = reader;
        let entrants = next_entrants(reader);
        Self {
            aspects: state.aspects.clone(),
            calling_on_signals: state.calling_on_signals.clone(),
            failed: state.failures.clone(),
            lies: state.lies.clone(),
            crossings: state.crossings.clone(),
            routes: route_shapes(state),
            locked_routes: lock_shapes(state),
            pending: pending_route(state).cloned(),
            arrivals: next_exit_arrivals(&entrants),
            pending_runs: pending_runs_count(state),
            actions_due: actions_due(reader, &entrants),
            scoring: scoring_basis(reader, max_lateness),
            disruptions: build_disruptions(state),
            failures: build_failures(graph, state),
        }
    }

    /// What has changed since the last call, or since this was made.
    pub fn drain(&mut self, reader: Reader<'_>, max_lateness: &MaxLateness) -> SimViewChanges {
        let Reader { graph, state, .. } = reader;
        let entrants = next_entrants(reader);
        let arrivals = next_exit_arrivals(&entrants);
        let pending_runs = pending_runs_count(state);
        let due = actions_due(reader, &entrants);
        let scoring = scoring_basis(reader, max_lateness);
        let disruptions = build_disruptions(state);
        let failures = build_failures(graph, state);

        // why: a signal can fail while it is red, which moves no aspect. Each is brought up to date, whether or not another differs.
        let signals_changed = changed(&mut self.aspects, &state.aspects)
            | changed(&mut self.calling_on_signals, &state.calling_on_signals)
            | changed(&mut self.failed, &state.failures);
        let pending = pending_route(state);
        let pending_changed = self.pending.as_ref() != pending;
        if pending_changed {
            self.pending = pending.cloned();
        }

        SimViewChanges {
            time: state.time,
            run: state.run,
            speed: state.speed,
            message: state.messages.first().cloned(),
            trains: build_trains(reader),
            counters: state.counters.clone(),
            signals: signals_changed.then(|| build_signals(graph, state)),
            points: changed(&mut self.lies, &state.lies).then(|| build_points(graph, state)),
            level_crossings: changed(&mut self.crossings, &state.crossings)
                .then(|| build_level_crossings(graph, state)),
            routes: changed(&mut self.routes, &route_shapes(state))
                .then(|| build_routes(graph, state)),
            locked_routes: changed(&mut self.locked_routes, &lock_shapes(state))
                .then(|| build_locked_routes(graph, state)),
            pending_route: pending_changed.then(|| build_pending_route(graph, state)),
            arrivals: changed(&mut self.arrivals, &arrivals).then_some(arrivals),
            upcoming: changed(&mut self.pending_runs, &pending_runs)
                .then(|| upcoming_trains(reader)),
            actions_due: changed(&mut self.actions_due, &due).then_some(due),
            scoring: changed(&mut self.scoring, &scoring).then_some(scoring),
            disruptions: changed(&mut self.disruptions, &disruptions).then_some(disruptions),
            failures: changed(&mut self.failures, &failures).then_some(failures),
        }
    }
}

/// Puts a value in place of another, if there is one.
fn replace<T>(old: &mut T, new: Option<T>) {
    if let Some(new) = new {
        *old = new;
    }
}

/// Lays changes over the view they follow. A section that was not sent is left as it is.
pub fn apply_view_changes(view: &mut SimView, changes: SimViewChanges) {
    let SimViewChanges {
        time,
        run,
        speed,
        message,
        trains,
        counters,
        signals,
        points,
        level_crossings,
        routes,
        locked_routes,
        pending_route,
        arrivals,
        upcoming,
        actions_due,
        scoring,
        disruptions,
        failures,
    } = changes;
    view.time = time;
    view.run = run;
    view.speed = speed;
    view.message = message;
    view.trains = trains;
    view.counters = counters;
    replace(&mut view.signals, signals);
    replace(&mut view.points, points);
    replace(&mut view.level_crossings, level_crossings);
    replace(&mut view.routes, routes);
    replace(&mut view.locked_routes, locked_routes);
    replace(&mut view.pending_route, pending_route);
    replace(&mut view.arrivals, arrivals);
    replace(&mut view.upcoming, upcoming);
    replace(&mut view.actions_due, actions_due);
    replace(&mut view.scoring, scoring);
    replace(&mut view.disruptions, disruptions);
    replace(&mut view.failures, failures);
}
