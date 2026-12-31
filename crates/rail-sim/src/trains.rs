//! How a train moves, stops and is stopped.
//!
//! why: a train is a fixed number of cells laid back from its front. Each step it brakes
//! toward the nearest thing it must stop for. It never reads the timetable; the
//! runner tells it where it is due to stop. As in RailOS, a train obeys signals and
//! little else: it does not look out for points set against it, nor, when it runs
//! to its timetable, for a train ahead.

use std::cell::OnceCell;

use rail_core::map::connectivity::link_index_for_offset;
use rail_core::numbers;
use rail_core::timetable::{Cell, TrainSpec};
use rail_core::track::{TrackKind, opposite_link};

use crate::calling_on::{CALL_ON_MAX_SPEED_MS, clear_calling_on_signal, cleared_call_on_node};
use crate::crossings::hits_road_traffic;
use crate::failures::{FAILED_LIMIT_KMH, slows_trains};
use crate::graph::{
    NodeId, PerNode, RailGraph, RailIndex, Seg, crossing_diagonal, diagonal_keys_of,
    is_facing_signal, leaves_map, node_at, occ_key_of, path_of, seg_length, step_from,
};
use crate::occupancy::{Held, follow_seg, lies_against, next_seg, train_keys};
use crate::types::{
    SignallerOrder, SimState, Train, TrainControl, TrainId, TrainStatus, TrainWorking, WaitReason,
};

/// why: RailOS's two default elements of 100 m; the look-ahead and split and join share it out in metres.
const DEFAULT_TRAIN_LENGTH_M: f64 = 200.0;
/// why: RailOS draws and occupies every train as two elements whatever their
/// length in metres. Track length sets how long a cell takes to cross, not how
/// many cells the train covers, so a train does not stretch over short track.
pub const TRAIN_CELLS: f64 = 2.0;
const G: f64 = 9.81;
/// why: RailOS takes 80% of a train's power as reaching the rail.
const POWER_AT_RAIL: f64 = 0.8;
/// why: how fast a train with no power slows down, in m/s², as in RailOS.
const COASTING_BRAKE: f64 = 0.03;
/// why: as in RailOS, buffers met at up to 1 km/h stop a train without harm.
const BUFFER_SPEED_MS: f64 = 1.0 / 3.6;
/// why: closer than this counts as arrived, so the train does not creep up to the stop forever.
const SNAP_M: f64 = 0.05;
/// why: the approach speed the brakes can always stop from, inside one step.
const CREEP_SPEED: f64 = 1.0;
/// why: a signaller step of one element is limited to 15 km/h.
const STEP_SPEED_MS: f64 = 15.0 / 3.6;
/// why: stops are planned on half the full brake, so a late application still stops short.
const PLANNING_BRAKE_FRACTION: f64 = 0.5;

#[derive(Debug, Clone, PartialEq)]
pub enum MoveEvent {
    Entered {
        train: TrainId,
        seg: Seg,
        from: Seg,
        /// why: the signal's calling-on is cleared before the event is dealt with.
        called_on: bool,
    },
    Left {
        train: TrainId,
        seg: Seg,
    },
    Stopped {
        train: TrainId,
        reason: Option<WaitReason>,
    },
    Spad {
        train: TrainId,
        seg: Seg,
    },
    Crash {
        train: TrainId,
        others: Vec<TrainId>,
    },
    CrossingCrash {
        train: TrainId,
        seg: Seg,
    },
    BufferCrash {
        train: TrainId,
        seg: Seg,
    },
    Derailed {
        train: TrainId,
        seg: Seg,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct StartPosition {
    pub segs: Vec<Seg>,
    pub front_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainSpan {
    pub seg: Seg,
    /// why: a share of the cell, from 0 at the end it is entered by to 1.
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, Copy)]
struct Ahead {
    /// why: metres to the nearest stop, or infinity when nothing ahead requires one.
    authority: f64,
    reason: Option<WaitReason>,
    /// why: metres per second the limits ahead allow right now, after braking for each one.
    limit: f64,
}

fn planning_brake(train: &Train) -> f64 {
    train.brake_rate * PLANNING_BRAKE_FRACTION
}

/// why: a failed train keeps its `power_w`, so a repair has nothing to restore.
pub fn has_power(train: &Train) -> bool {
    train.power_w > 0.0 && !train.failed
}

/// why: a wreck stays where it is until the signaller removes it.
pub fn is_wrecked(train: &Train) -> bool {
    matches!(train.status, TrainStatus::Crashed | TrainStatus::Derailed)
}

fn in_timetable_mode(train: &Train) -> bool {
    matches!(train.control, TrainControl::Timetable)
}

fn order_of(train: &Train) -> Option<SignallerOrder> {
    match train.control {
        TrainControl::Timetable => None,
        TrainControl::Signaller { order, .. } => Some(order),
    }
}

fn set_order(train: &mut Train, new: SignallerOrder) {
    if let TrainControl::Signaller { order, .. } = &mut train.control {
        *order = new;
    }
}

pub fn effective_max_speed(train: &Train) -> f64 {
    let base = match (&train.control, train.signaller_max_speed) {
        (TrainControl::Signaller { .. }, Some(cap)) => numbers::min(train.max_speed, cap),
        (TrainControl::Signaller { .. }, None) | (TrainControl::Timetable, _) => train.max_speed,
    };
    if train.calling_on {
        numbers::min(base, CALL_ON_MAX_SPEED_MS)
    } else {
        base
    }
}

pub fn train_from_spec(
    id: TrainId,
    headcode: impl Into<String>,
    description: impl Into<String>,
    spec: &TrainSpec,
    working: TrainWorking,
) -> Train {
    Train {
        id,
        headcode: headcode.into(),
        description: description.into(),
        mass_kg: spec.mass_tonnes * 1000.0,
        power_w: spec.power_kw * 1000.0,
        failed: false,
        join_refused: false,
        brake_rate: (spec.brake_force_tonnes * G) / spec.mass_tonnes,
        max_speed: spec.max_speed_kmh / 3.6,
        signaller_max_speed: spec.signaller_speed_kmh.map(|kmh| kmh / 3.6),
        length_m: DEFAULT_TRAIN_LENGTH_M,
        segs: Vec::new(),
        front_m: 0.0,
        speed: spec.start_speed_kmh / 3.6,
        status: TrainStatus::Running,
        wait: None,
        control: TrainControl::Timetable,
        reminder: None,
        action_reminders: Vec::new(),
        calling_on: false,
        allowed_call_on_node: None,
        delay_s: 0.0,
        working,
    }
}

/// why: a rear cell that is an exit places the train just outside, front at the
/// exit's outer edge, so it enters rather than starting already on the map.
pub fn start_position(
    graph: &RailGraph,
    lies: &PerNode<RailIndex>,
    rear: Cell,
    front: Cell,
) -> Option<StartPosition> {
    let rear_id = node_at(graph, rear)?;
    let front_id = node_at(graph, front)?;
    let link = link_index_for_offset(
        front.gx.checked_sub(rear.gx)?,
        front.gy.checked_sub(rear.gy)?,
    )?;
    let rear_node = &graph[rear_id];
    if let (TrackKind::Exit, Some(dead)) = (rear_node.kind, rear_node.dead_end) {
        let outside = Seg {
            node: rear_id,
            entry: dead,
            exit: opposite_link(dead),
        };
        return Some(StartPosition {
            segs: vec![outside],
            front_m: 0.0,
        });
    }
    let mut leading = rear_node.paths.iter().filter(|p| p.exit == link);
    let first = leading.clone().next()?;
    let rear_path = leading.find(|p| p.rail == lies[rear_id]).unwrap_or(first);
    let front_seg = follow_seg(graph, lies, step_from(graph, rear_id, link)?)?;
    if front_seg.node != front_id {
        return None;
    }
    let rear_seg = Seg {
        node: rear_id,
        entry: rear_path.entry,
        exit: rear_path.exit,
    };
    Some(StartPosition {
        segs: vec![rear_seg, front_seg],
        front_m: seg_length(graph, front_seg),
    })
}

/// why: the same answer as `holder_of` gives, without a list of the whole railway for each train asked about.
fn in_the_way(graph: &RailGraph, held: Seg, seg: Seg) -> bool {
    occ_key_of(graph, held) == occ_key_of(graph, seg)
        || diagonal_keys_of(graph, seg)
            .map(crossing_diagonal)
            .any(|crossing| diagonal_keys_of(graph, held).any(|key| key == crossing))
}

fn train_occupies(graph: &RailGraph, train: &Train, segs: &[Seg]) -> bool {
    let mut held = train.segs.iter();
    held.any(|&held| segs.iter().any(|&seg| in_the_way(graph, held, seg)))
}

pub fn segs_occupied<'a>(
    graph: &RailGraph,
    trains: impl IntoIterator<Item = &'a Train>,
    segs: &[Seg],
    except: Option<TrainId>,
) -> bool {
    trains
        .into_iter()
        .any(|train| Some(train.id) != except && train_occupies(graph, train, segs))
}

fn front(train: &Train) -> Seg {
    match train.segs.last() {
        Some(&seg) => seg,
        None => unreachable!("{} is not on the railway", train.headcode),
    }
}

pub fn speed_limit(graph: &RailGraph, state: &SimState, seg: Seg) -> f64 {
    let booked = path_of(graph, seg).map_or(0.0, |path| path.speed_kmh);
    // why: track already slower keeps its own limit, where RailOS would raise it.
    let limit = if slows_trains(graph, state, seg.node) {
        numbers::min(booked, FAILED_LIMIT_KMH)
    } else {
        booked
    };
    limit / 3.6
}

/// why: the look-ahead has to cover the braking distance from the train's current speed.
fn horizon(train: &Train) -> f64 {
    let v = numbers::max(train.speed, effective_max_speed(train));
    (v * v) / (2.0 * planning_brake(train)) + train.length_m
}

pub fn location_of(graph: &RailGraph, seg: Option<Seg>) -> Option<&str> {
    graph[seg?.node].location.as_deref()
}

/// why: what a train goes by as it looks ahead, gathered once for the whole look.
struct Outlook<'a> {
    graph: &'a RailGraph,
    state: &'a SimState,
    train: &'a Train,
    /// why: the track every other train holds. Most looks never ask, so it is only gathered when one does.
    others: OnceCell<Held<TrainId>>,
    stop_at: Option<&'a str>,
    allowed_red_signal_node: Option<NodeId>,
}

impl<'a> Outlook<'a> {
    fn new(
        graph: &'a RailGraph,
        state: &'a SimState,
        train: &'a Train,
        stop_at: Option<&'a str>,
    ) -> Self {
        Self {
            graph,
            state,
            train,
            others: OnceCell::new(),
            stop_at,
            allowed_red_signal_node: match train.control {
                TrainControl::Signaller {
                    allowed_red_signal_node,
                    ..
                } => allowed_red_signal_node,
                TrainControl::Timetable => cleared_call_on_node(graph, state, train),
            },
        }
    }

    fn is_red(&self, seg: Seg) -> bool {
        is_red_against(self.graph, self.state, self.allowed_red_signal_node, seg)
    }

    fn train_on(&self, seg: Seg) -> bool {
        let others = self.others.get_or_init(|| {
            let trains = self.state.trains.iter();
            train_keys(self.graph, trains.filter(|t| t.id != self.train.id))
        });
        others.has(occ_key_of(self.graph, seg))
    }
}

pub fn is_red_against(
    graph: &RailGraph,
    state: &SimState,
    allowed_red_signal_node: Option<NodeId>,
    seg: Seg,
) -> bool {
    is_facing_signal(graph, seg)
        && state.aspects[seg.node] == 0
        && Some(seg.node) != allowed_red_signal_node
}

/// why: as far as the next signal, whatever it shows, because beyond it the signal does the protecting.
fn clear_to_next_signal(outlook: &Outlook<'_>) -> bool {
    let &Outlook {
        graph,
        state,
        train,
        ..
    } = outlook;
    let mut ahead = next_seg(graph, &state.lies, front(train));
    for _ in 0..graph.nodes.0.len() {
        let Some(seg) = ahead else { break };
        if outlook.train_on(seg) {
            return false;
        }
        if is_facing_signal(graph, seg) {
            return true;
        }
        ahead = next_seg(graph, &state.lies, seg);
    }
    true
}

/// why: a train standing right behind another does not start into it. Once held
/// it waits for the line to be clear as far as the next signal, or it would set
/// off as soon as the one ahead moved a cell and run into the back of it.
fn is_held_behind_train(outlook: &Outlook<'_>) -> bool {
    let &Outlook {
        graph,
        state,
        train,
        ..
    } = outlook;
    if !in_timetable_mode(train) || train.speed > 0.0 {
        return false;
    }
    let Some(next) = next_seg(graph, &state.lies, front(train)) else {
        return false;
    };
    if outlook.is_red(next) {
        return false;
    }
    outlook.train_on(next)
        || (train.wait == Some(WaitReason::Train) && !clear_to_next_signal(outlook))
}

/// why: a train due to leave a platform asks this first, so it is not logged as gone while it cannot move.
pub fn held_behind_train(graph: &RailGraph, state: &SimState, train: &Train) -> bool {
    is_held_behind_train(&Outlook::new(graph, state, train, None))
}

fn look_ahead(outlook: &Outlook<'_>) -> Ahead {
    let &Outlook {
        graph,
        state,
        train,
        ..
    } = outlook;
    let mut seg = front(train);
    let mut dist = seg_length(graph, seg) - train.front_m;
    let mut limit = train
        .segs
        .iter()
        .map(|&s| speed_limit(graph, state, s))
        .fold(effective_max_speed(train), numbers::min);
    let bp = planning_brake(train);
    let reach = horizon(train);
    if is_held_behind_train(outlook) {
        return Ahead {
            authority: 0.0,
            reason: Some(WaitReason::Train),
            limit,
        };
    }
    while dist < reach {
        let next = next_seg(graph, &state.lies, seg);
        let reason = stop_reason(outlook, seg, next);
        if reason.is_some() {
            return Ahead {
                authority: numbers::max(0.0, dist),
                reason,
                limit,
            };
        }
        let Some(next) = next else { break };
        let lim = speed_limit(graph, state, next);
        limit = numbers::min(limit, (lim * lim + 2.0 * bp * dist).sqrt());
        dist += seg_length(graph, next);
        seg = next;
    }
    Ahead {
        authority: f64::INFINITY,
        reason: None,
        limit,
    }
}

/// why: no `next` means the train is leaving the railway, which is not itself a reason to stop.
fn stop_reason(outlook: &Outlook<'_>, seg: Seg, next: Option<Seg>) -> Option<WaitReason> {
    let &Outlook {
        graph,
        train,
        stop_at,
        ..
    } = outlook;
    let due_here = stop_at.is_some() && location_of(graph, Some(seg)) == stop_at;
    if due_here && location_of(graph, next) != stop_at {
        return Some(WaitReason::Station);
    }
    let Some(next) = next else {
        return (!leaves_map(graph, seg)).then_some(WaitReason::Buffers);
    };
    if outlook.is_red(next) {
        return Some(WaitReason::Signal);
    }
    // why: RailOS trains stop behind another only at a platform they are due to call at, or when the signaller drives them. Anywhere else, only a signal keeps them apart.
    let looks_out = due_here || !in_timetable_mode(train);
    (looks_out && outlook.train_on(next)).then_some(WaitReason::Train)
}

fn next_speed(graph: &RailGraph, train: &Train, ahead: Ahead, dt: f64) -> f64 {
    let bp = planning_brake(train);
    let room = ahead.authority - SNAP_M;
    let curve = if ahead.authority == f64::INFINITY {
        f64::INFINITY
    } else {
        numbers::max(
            (2.0 * bp * numbers::max(0.0, room)).sqrt(),
            numbers::min(CREEP_SPEED, ahead.authority / dt),
        )
    };
    let target = numbers::min(ahead.limit, curve);
    let v = train.speed;
    if v > target {
        return numbers::max(target, v - train.brake_rate * dt);
    }
    if !has_power(train) {
        return numbers::min(target, coasted_speed(graph, train, dt));
    }
    numbers::min(target, powered_speed(train, dt))
}

/// why: RailOS puts constant power into a train with no limit for grip, and its timetables count on that. Worked out from energy, as power over speed has no answer at rest.
fn powered_speed(train: &Train, dt: f64) -> f64 {
    let energy_per_kg = (train.power_w * POWER_AT_RAIL * dt) / train.mass_kg;
    (train.speed * train.speed + 2.0 * energy_per_kg).sqrt()
}

/// why: a train coming in or going out keeps its speed, as in RailOS, so it never stands half off the railway.
fn coasted_speed(graph: &RailGraph, train: &Train, dt: f64) -> f64 {
    if graph[front(train).node].kind == TrackKind::Exit {
        return train.speed;
    }
    numbers::max(0.0, train.speed - COASTING_BRAKE * dt)
}

fn apply_signaller_order(train: &Train, ahead: Ahead) -> Ahead {
    match order_of(train) {
        None | Some(SignallerOrder::Move) => ahead,
        Some(SignallerOrder::Stop) => Ahead {
            limit: 0.0,
            ..ahead
        },
        Some(SignallerOrder::Step { remaining_m }) => Ahead {
            authority: numbers::min(ahead.authority, remaining_m),
            reason: if remaining_m <= ahead.authority {
                Some(WaitReason::Signaller)
            } else {
                ahead.reason
            },
            limit: numbers::min(ahead.limit, STEP_SPEED_MS),
        },
    }
}

fn can_stop_at_boundary(train: &Train, authority: f64) -> bool {
    train.speed <= CREEP_SPEED
        || train.speed * train.speed <= 2.0 * train.brake_rate * authority + 0.5
}

/// why: RailOS stops a train dead only at a platform it is due to call at, and
/// at the end of a step the signaller ordered. Anything else that it is too
/// fast to stop for, it runs into.
fn stops_dead(train: &Train, reason: Option<WaitReason>) -> bool {
    match reason {
        Some(WaitReason::Train) => in_timetable_mode(train),
        Some(WaitReason::Station | WaitReason::Signaller) => true,
        None | Some(WaitReason::Signal | WaitReason::Buffers | WaitReason::Power) => false,
    }
}

fn stop_train_at_boundary(
    train: &mut Train,
    ahead: Ahead,
    was_moving: bool,
    is_stopping: bool,
    events: &mut Vec<MoveEvent>,
) -> f64 {
    if was_moving || (train.wait.is_none() && ahead.reason == Some(WaitReason::Station)) {
        events.push(MoveEvent::Stopped {
            train: train.id,
            reason: ahead.reason,
        });
    }
    train.speed = 0.0;
    train.status = TrainStatus::Waiting;
    train.wait = ahead
        .reason
        .or(is_stopping.then_some(WaitReason::Signaller));
    if let Some(SignallerOrder::Step { .. }) = order_of(train) {
        set_order(train, SignallerOrder::Stop);
        train.wait = ahead.reason.or(Some(WaitReason::Signaller));
    }
    if !has_power(train) {
        train.wait = Some(WaitReason::Power);
    }
    ahead.authority
}

fn settle_train_motion(
    train: &mut Train,
    ahead: Ahead,
    distance: f64,
    was_moving: bool,
    is_stopping: bool,
    events: &mut Vec<MoveEvent>,
) -> f64 {
    let reaches_stop = distance >= ahead.authority - 1e-6
        && (can_stop_at_boundary(train, ahead.authority) || stops_dead(train, ahead.reason));
    if reaches_stop {
        return stop_train_at_boundary(train, ahead, was_moving, is_stopping, events);
    }
    if distance > 0.0 {
        train.status = TrainStatus::Running;
        train.wait = None;
    } else if !has_power(train) {
        if was_moving {
            events.push(MoveEvent::Stopped {
                train: train.id,
                reason: Some(WaitReason::Power),
            });
        }
        train.status = TrainStatus::Waiting;
        train.wait = Some(WaitReason::Power);
    } else if is_stopping && train.speed == 0.0 {
        train.status = TrainStatus::Waiting;
        let near = ahead.reason.filter(|_| ahead.authority <= 1.0);
        train.wait = near.or(Some(WaitReason::Signaller));
    }
    distance
}

/// why: a step ends once it is within reach of the end of the cell, and a train left just short of it covers three cells, so it would reverse into the wrong one.
fn move_of_step(train: &Train, distance: f64) -> f64 {
    match order_of(train) {
        Some(SignallerOrder::Step { remaining_m }) if remaining_m - distance <= SNAP_M => {
            remaining_m
        }
        _ => distance,
    }
}

fn advance_step_order(train: &mut Train, distance: f64) {
    let Some(SignallerOrder::Step { remaining_m }) = order_of(train) else {
        return;
    };
    let remaining_m = numbers::max(0.0, remaining_m - distance);
    if remaining_m <= SNAP_M {
        set_order(train, SignallerOrder::Stop);
        train.speed = 0.0;
        train.status = TrainStatus::Waiting;
        train.wait = Some(WaitReason::Signaller);
    } else {
        set_order(train, SignallerOrder::Step { remaining_m });
    }
}

/// why: a dwelling, crashed, or finished train stands still. `stop_at` is the next place the runner says it is due.
pub fn move_train(
    graph: &RailGraph,
    state: &mut SimState,
    train: TrainId,
    stop_at: Option<&str>,
    dt: f64,
    events: &mut Vec<MoveEvent>,
) {
    let moving = &state.trains[train];
    match moving.status {
        TrainStatus::Running | TrainStatus::Waiting => {}
        TrainStatus::Dwelling
        | TrainStatus::Spad
        | TrainStatus::Crashed
        | TrainStatus::Derailed
        | TrainStatus::Finished => return,
    }

    let ahead = apply_signaller_order(
        moving,
        look_ahead(&Outlook::new(graph, state, moving, stop_at)),
    );
    let is_stopping = order_of(moving) == Some(SignallerOrder::Stop);
    let was_moving = moving.speed > 0.0;
    let speed = next_speed(graph, moving, ahead, dt);

    let moving = &mut state.trains[train];
    moving.speed = speed;
    let settled = settle_train_motion(moving, ahead, speed * dt, was_moving, is_stopping, events);
    let distance = move_of_step(moving, settled);
    advance_front(graph, state, train, distance, events);
    let moving = &mut state.trains[train];
    advance_step_order(moving, distance);
    drop_rear(graph, moving, events);
}

fn consume_red_signal_authority(state: &mut SimState, train: TrainId, node: NodeId) -> bool {
    let entering = &mut state.trains[train];
    let mut was_allowed = false;
    if let TrainControl::Signaller {
        allowed_red_signal_node,
        ..
    } = &mut entering.control
        && *allowed_red_signal_node == Some(node)
    {
        *allowed_red_signal_node = None;
        was_allowed = true;
    }
    if entering.allowed_call_on_node == Some(node) {
        entering.allowed_call_on_node = None;
        clear_calling_on_signal(state, node);
        was_allowed = true;
    }
    was_allowed
}

fn record_entry_hazards(
    graph: &RailGraph,
    state: &SimState,
    train: TrainId,
    next: Seg,
    was_allowed: bool,
    events: &mut Vec<MoveEvent>,
) {
    if !was_allowed && is_facing_signal(graph, next) && state.aspects[next.node] == 0 {
        events.push(MoveEvent::Spad { train, seg: next });
    }
    // why: faster than a crawl onto a crossing whose barriers are not down is a strike, as RailOS treats it.
    if hits_road_traffic(graph, state, next, state.trains[train].speed) {
        events.push(MoveEvent::CrossingCrash { train, seg: next });
    }
    // why: asked of each train in turn, because one may be clearing a crossed corner as another reaches it, and both are hit.
    let others: Vec<TrainId> = state
        .trains
        .iter()
        .filter(|t| t.id != train && train_occupies(graph, t, &[next]))
        .map(|t| t.id)
        .collect();
    if !others.is_empty() {
        events.push(MoveEvent::Crash { train, others });
    }
}

fn advance_front(
    graph: &RailGraph,
    state: &mut SimState,
    train: TrainId,
    distance: f64,
    events: &mut Vec<MoveEvent>,
) {
    state.trains[train].front_m += distance;
    loop {
        let moving = &mut state.trains[train];
        let current = front(moving);
        let len = seg_length(graph, current);
        if moving.front_m <= len + 1e-9 || leaves_map(graph, current) {
            return;
        }
        // why: only once the whole cell is behind the front, as in RailOS, so a train that stops at its end has not derailed yet.
        if lies_against(graph, &state.lies, current) {
            moving.front_m = len;
            events.push(MoveEvent::Derailed {
                train,
                seg: current,
            });
            return;
        }
        let Some(next) = next_seg(graph, &state.lies, current) else {
            moving.front_m = len;
            if moving.speed > BUFFER_SPEED_MS {
                events.push(MoveEvent::BufferCrash {
                    train,
                    seg: current,
                });
            }
            return;
        };
        moving.front_m -= len;
        moving.segs.push(next);
        events.push(MoveEvent::Entered {
            train,
            seg: next,
            from: current,
            called_on: moving.allowed_call_on_node == Some(next.node),
        });
        let was_allowed = consume_red_signal_authority(state, train, next.node);
        record_entry_hazards(graph, state, train, next, was_allowed, events);
    }
}

/// why: a zero-length cell is crossed at once, so the front counts as through it.
pub fn cells_into(graph: &RailGraph, seg: Seg, metres: f64) -> f64 {
    let len = seg_length(graph, seg);
    if len > 0.0 { metres / len } else { 1.0 }
}

/// why: past an exit's outer edge the front keeps counting, so the train runs off the map whole.
fn cells_behind_front(graph: &RailGraph, train: &Train) -> f64 {
    cells_into(graph, front(train), train.front_m) + train.segs.len() as f64 - 1.0
}

fn drop_rear(graph: &RailGraph, train: &mut Train, events: &mut Vec<MoveEvent>) {
    let mut behind_front = cells_behind_front(graph, train);
    while let Some(&rear) = train.segs.first() {
        if behind_front - 1.0 < TRAIN_CELLS {
            return;
        }
        train.segs.remove(0);
        if train.segs.is_empty() {
            events.push(MoveEvent::Left {
                train: train.id,
                seg: rear,
            });
            return;
        }
        behind_front -= 1.0;
    }
}

pub fn safe_entry_speed(graph: &RailGraph, state: &SimState, train: &Train) -> f64 {
    let ahead = look_ahead(&Outlook::new(graph, state, train, None));
    let stop = (2.0 * planning_brake(train) * ahead.authority).sqrt();
    numbers::min(numbers::min(train.speed, ahead.limit), stop)
}

/// why: rear first. The rear may stand part way into the first cell and the
/// front part way into the last, which is what the renderer clips to.
pub fn train_spans(graph: &RailGraph, train: &Train) -> Vec<TrainSpan> {
    let mut spans = Vec::new();
    let Some(&lead) = train.segs.last() else {
        return spans;
    };
    let front_at = cells_into(graph, lead, train.front_m);
    // why: cells past an exit's outer edge are already off the map, so they must not be drawn.
    let mut remaining = TRAIN_CELLS - numbers::max(0.0, front_at - 1.0);
    let mut front_here = numbers::min(front_at, 1.0);
    for &seg in train.segs.iter().rev() {
        if remaining <= 0.0 {
            break;
        }
        let covered = numbers::min(front_here, remaining);
        spans.push(TrainSpan {
            seg,
            from: front_here - covered,
            to: front_here,
        });
        remaining -= covered;
        front_here = 1.0;
    }
    spans.reverse();
    spans
}

#[cfg(test)]
mod tests;
