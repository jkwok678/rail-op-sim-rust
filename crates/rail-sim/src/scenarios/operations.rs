//! Random play: what the signaller does on a railway, and with which trains.

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use proptest::strategy::Union;
use rail_core::timetable::{Action, Cell, FinishExit, Service, SimTime, StartNew};

use super::railways::{ALL, CAN_FAIL, Entry, Places, Railway, SIGNAL_ROWS};
use crate::fixtures::{cell, service, t};
use crate::graph::{RailGraph, is_facing_signal};
use crate::occupancy::next_seg;
use crate::types::{RouteKind, SimCommand, SimState, TrainId};

/// Cancels a route by one of its cells.
///
/// why: picks a cell of a route that is set when it runs, so cuts along a route are tried often, not by luck.
#[derive(Debug, Clone, Copy)]
pub(super) struct CancelInRoute {
    pub route: usize,
    pub index: usize,
    /// why: picks among the signals on the route and the cells beside them, where the cutting rules differ.
    pub near_signal: bool,
    pub lock: bool,
}

/// Sets a route ahead of a train, waits until cancelling it needs a lock, then cancels it with one.
#[derive(Debug, Clone, Copy)]
pub(super) struct LockAhead {
    pub pick: usize,
    pub to: Cell,
    pub kind: RouteKind,
}

#[derive(Debug, Clone)]
pub(super) enum Op {
    Command(SimCommand),
    CancelInRoute(CancelInRoute),
    LockAhead(LockAhead),
    Advance { steps: u32 },
    Train { order: TrainOrder, pick: usize },
}

#[derive(Debug, Clone, Copy)]
pub(super) enum TrainOrder {
    TakeControl,
    RestoreTimetable,
    Stop,
    MoveForwards,
    StepForward,
    PassRed,
    ChangeDirection,
    RemoveTrain,
    SignallerJoin,
    BecomeNewService,
    SkipActions,
}

const SAFE_TRAIN_ORDERS: [TrainOrder; 5] = [
    TrainOrder::TakeControl,
    TrainOrder::RestoreTimetable,
    TrainOrder::Stop,
    TrainOrder::MoveForwards,
    TrainOrder::StepForward,
];

/// why: these let the signaller drive past a red, turn a train to face an unsignalled crossing, or rewrite a working, so they may cause SPADs and crashes.
const UNSAFE_TRAIN_ORDERS: [TrainOrder; 6] = [
    TrainOrder::PassRed,
    TrainOrder::ChangeDirection,
    TrainOrder::RemoveTrain,
    TrainOrder::SignallerJoin,
    TrainOrder::BecomeNewService,
    TrainOrder::SkipActions,
];

fn wrapped<T>(items: &[T], pick: usize) -> Option<&T> {
    items.get(pick % items.len().max(1))
}

pub(super) fn train_command(state: &SimState, order: TrainOrder, pick: usize) -> SimCommand {
    let train_id = wrapped(&state.trains.ids(), pick).map_or(TrainId(999), |&id| id);
    match order {
        TrainOrder::TakeControl => SimCommand::TakeControl { train_id },
        TrainOrder::RestoreTimetable => SimCommand::RestoreTimetable { train_id },
        TrainOrder::Stop => SimCommand::Stop { train_id },
        TrainOrder::MoveForwards => SimCommand::MoveForwards { train_id },
        TrainOrder::StepForward => SimCommand::StepForward { train_id },
        TrainOrder::PassRed => SimCommand::PassRed { train_id },
        TrainOrder::ChangeDirection => SimCommand::ChangeDirection { train_id },
        TrainOrder::RemoveTrain => SimCommand::RemoveTrain { train_id },
        TrainOrder::SignallerJoin => SimCommand::SignallerJoin { train_id },
        TrainOrder::BecomeNewService => SimCommand::BecomeNewService { train_id },
        TrainOrder::SkipActions => SimCommand::SkipActions {
            train_id,
            to_index: i64::try_from(pick).unwrap(),
        },
    }
}

/// why: a cell off the map when no route is set, so the command is still a valid refusal.
fn cell_in_route(graph: &RailGraph, state: &SimState, pick: CancelInRoute) -> Cell {
    let Some(route) = wrapped(&state.routes, pick.route) else {
        return cell(-1, -1);
    };
    let near = |i: usize| {
        let beside = route.segs.iter().skip(i.saturating_sub(1));
        let count = if i == 0 { 2 } else { 3 };
        beside.take(count).any(|&seg| is_facing_signal(graph, seg))
    };
    let mut indices: Vec<usize> = (0..route.segs.len()).collect();
    if pick.near_signal && indices.iter().any(|&i| near(i)) {
        indices.retain(|&i| near(i));
    }
    wrapped(&indices, pick.index).map_or(cell(-1, -1), |&i| graph[route.segs[i].node].cell)
}

impl CancelInRoute {
    pub fn command(self, graph: &RailGraph, state: &SimState) -> SimCommand {
        SimCommand::CancelRoute {
            at: cell_in_route(graph, state, self),
            lock: self.lock,
        }
    }
}

impl LockAhead {
    /// why: a route from the first signal ahead of a train, so a train is soon running towards a route that can then be cancelled too late for it.
    pub fn route(self, graph: &RailGraph, state: &SimState) -> SimCommand {
        let train = wrapped(&state.trains.ids(), self.pick).copied();
        let mut seg = train.and_then(|id| state.trains[id].segs.last().copied());
        for _ in 0..graph.nodes.0.len() {
            seg = seg.and_then(|seg| next_seg(graph, &state.lies, seg));
            if seg.is_none_or(|seg| is_facing_signal(graph, seg)) {
                break;
            }
        }
        SimCommand::SetRoute {
            from: seg.map_or(self.to, |seg| graph[seg.node].cell),
            to: self.to,
            kind: self.kind,
            via: Vec::new(),
        }
    }
}

pub(super) fn route_kind() -> impl Strategy<Value = RouteKind> + Clone {
    select(
        &[
            RouteKind::Auto,
            RouteKind::Preferred,
            RouteKind::Unrestricted,
        ][..],
    )
}

/// why: mostly the cells a command is meant for, with the odd other cell so its refusals run too.
fn biased_to(cells: &[Cell], fallback: &BoxedStrategy<Cell>) -> BoxedStrategy<Cell> {
    if cells.is_empty() {
        return fallback.clone();
    }
    prop_oneof![6 => select(cells.to_vec()), 1 => fallback.clone()].boxed()
}

fn op(places: &Places, safe: bool) -> BoxedStrategy<Op> {
    let at = prop_oneof![
        4 => select(places.endpoints.clone()),
        2 => select(places.cells.clone()),
        1 => (-1..=10, -1..=4).prop_map(|(gx, gy)| cell(gx, gy)),
    ]
    .boxed();
    let endpoint = biased_to(&places.endpoints, &at);
    let mut orders = SAFE_TRAIN_ORDERS.to_vec();
    if !safe {
        orders.extend(UNSAFE_TRAIN_ORDERS);
    }
    // why: a lock leaves a close train to pass a red signal, so only the property that lets the signaller cause SPADs locks, and it never does so in the safe one.
    let lock = if safe {
        Just(false).boxed()
    } else {
        proptest::bool::weighted(0.75).boxed()
    };
    let command = |strategy: BoxedStrategy<SimCommand>| strategy.prop_map(Op::Command).boxed();
    let just = |cmd: SimCommand| command(Just(cmd).boxed());
    let mut ops = vec![
        (1, just(SimCommand::Run)),
        (1, just(SimCommand::Pause)),
        (
            1,
            command(
                select(&[0.25, 1.0, 4.0, 16.0, 3.0][..])
                    .prop_map(|speed| SimCommand::SetSpeed { speed })
                    .boxed(),
            ),
        ),
        (
            1,
            command(
                (at.clone(), route_kind())
                    .prop_map(|(at, kind)| SimCommand::CheckRouteStart { at, kind })
                    .boxed(),
            ),
        ),
        (
            8,
            command(
                (
                    endpoint.clone(),
                    endpoint.clone(),
                    route_kind(),
                    vec(select(places.cells.clone()), 0..=1),
                )
                    .prop_map(|(from, to, kind, via)| SimCommand::SetRoute {
                        from,
                        to,
                        kind,
                        via,
                    })
                    .boxed(),
            ),
        ),
        (1, just(SimCommand::SetAllAutoRoutes)),
        (
            1,
            command(
                biased_to(&places.signals, &at)
                    .prop_map(|at| SimCommand::CallOn { at })
                    .boxed(),
            ),
        ),
        (
            4,
            command(
                (endpoint.clone(), lock.clone())
                    .prop_map(|(at, lock)| SimCommand::CancelRoute { at, lock })
                    .boxed(),
            ),
        ),
        (
            6,
            (0..=4_usize, 0..=30_usize, any::<bool>(), lock)
                .prop_map(|(route, index, near_signal, lock)| {
                    Op::CancelInRoute(CancelInRoute {
                        route,
                        index,
                        near_signal,
                        lock,
                    })
                })
                .boxed(),
        ),
        (
            3,
            command(
                biased_to(&places.switches, &at)
                    .prop_map(|at| SimCommand::TogglePoints { at })
                    .boxed(),
            ),
        ),
        // why: few railways have a crossing, so one that does clicks it often, and the rest only try the refusal.
        (
            if places.crossings.is_empty() { 1 } else { 10 },
            command(
                biased_to(&places.crossings, &at)
                    .prop_map(|at| SimCommand::ToggleCrossing { at })
                    .boxed(),
            ),
        ),
        (
            8,
            prop_oneof![3 => 1..=50_u32, 2 => 200..=1200_u32]
                .prop_map(|steps| Op::Advance { steps })
                .boxed(),
        ),
        (
            3,
            (select(orders), 0..=4_usize)
                .prop_map(|(order, pick)| Op::Train { order, pick })
                .boxed(),
        ),
    ];
    if !safe {
        let lock_ahead = (0..=4_usize, endpoint, route_kind())
            .prop_map(|(pick, to, kind)| Op::LockAhead(LockAhead { pick, to, kind }));
        ops.push((6, lock_ahead.boxed()));
    }
    Union::new_weighted(ops).boxed()
}

/// A train that comes in at one exit and is booked out at others.
#[derive(Debug, Clone)]
pub(super) struct Working {
    pub enters: SimTime,
    pub leaves: SimTime,
    pub at: Entry,
    pub exits: Vec<Cell>,
}

impl Working {
    pub fn service(&self, reference: &str) -> Service {
        let start = StartNew {
            warning: None,
            time: self.enters,
            rear: self.at.rear,
            front: self.at.front,
            signaller_control: None,
        };
        let finish = FinishExit {
            warning: None,
            time: self.leaves,
            exits: self.exits.clone(),
        };
        service(
            reference,
            vec![Action::StartNew(start), Action::FinishExit(finish)],
        )
    }
}

fn working(places: &Places) -> impl Strategy<Value = Working> + use<> {
    let exits = subsequence(places.exits.clone(), 1..=places.exits.len());
    (select(places.entries.clone()), 0..=8_u8, exits).prop_map(|(at, minutes, exits)| {
        let enters = t("06:00") + f64::from(minutes) * 60.0;
        Working {
            enters,
            leaves: enters + 600.0,
            at,
            exits,
        }
    })
}

#[derive(Debug, Clone)]
pub(super) struct Scenario {
    pub railway: Railway,
    /// `1A01` and on, in order.
    pub workings: Vec<Working>,
    pub placed: Vec<Entry>,
    pub running: bool,
    pub ops: Vec<Op>,
}

fn on(railway: Railway, safe: bool) -> impl Strategy<Value = Scenario> {
    let places = Places::of(&(railway.make)(), safe);
    let workings = if places.entries.is_empty() {
        Just(Vec::new()).boxed()
    } else {
        vec(working(&places), 0..=3).boxed()
    };
    (
        workings,
        vec(select(places.placements.clone()), 0..=3),
        proptest::bool::weighted(0.8),
        vec(op(&places, safe), 0..=60),
    )
        .prop_map(move |(workings, placed, running, ops)| Scenario {
            railway,
            workings,
            placed,
            running,
            ops,
        })
}

/// why: the railway comes first so every generated cell, entry and exit belongs to it.
pub(super) fn scenario(safe: bool) -> impl Strategy<Value = Scenario> {
    // why: a third of the runs are on lines with several signals, where a route has signals along it to be cut at.
    prop_oneof![2 => select(&ALL[..]), 1 => select(&SIGNAL_ROWS[..])]
        .prop_flat_map(move |railway| on(railway, safe))
}

/// On a railway whose points or signals can fail, with the seed that says when.
pub(super) fn failing_scenario(safe: bool) -> impl Strategy<Value = (Scenario, u32)> {
    let scenario = select(&CAN_FAIL[..]).prop_flat_map(move |railway| on(railway, safe));
    (scenario, 0..=0xffff_u32)
}
