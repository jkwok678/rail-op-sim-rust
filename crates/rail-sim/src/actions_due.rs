//! The trains that will soon need the signaller, and when.
//!
//! why: RailOS's Actions Due list, `CalcTimeToAct` and `UpdateActionsDuePanel`.
//! It looks as far as the next red signal, beyond any braking distance, so it
//! cannot use the look-ahead the trains drive by. It is worked out from the
//! state when a view is sent, and never stored.

use std::cmp::Ordering;

use rail_core::numbers;
use rail_core::timetable::{SimTime, Stop, repeat_headcode};

use crate::context::Reader;
use crate::delays::whole_minutes;
use crate::failures::has_failed;
use crate::graph::{Seg, occ_key_of, seg_length};
use crate::occupancy::{Held, next_seg, train_keys};
use crate::timetable::{
    Entrant, actions_of, arrive_at, expected_departure, next_stop, starting_under_signaller,
    train_for_run,
};
use crate::trains::{
    effective_max_speed, has_power, is_red_against, is_wrecked, location_of, speed_limit,
    start_position,
};
use crate::types::{
    RouteKind, SignallerOrder, SimState, Train, TrainControl, TrainId, TrainStatus, TrainWorking,
    WaitReason,
};
use crate::view_types::{ActionDueView, ActionPlace, Due};

const MAX_ACTIONS: usize = 20;
const HORIZON_S: f64 = 60.0 * 60.0;
/// why: RailOS calls anything under a quarter of a minute "NOW".
const NOW_S: f64 = 15.0;
const MIN_SPEED_KMH: f64 = 30.0;

/// why: an id no train has, for one that has yet to enter.
const NOT_ENTERED: TrainId = TrainId(-1);

struct Outlook<'a> {
    reader: Reader<'a>,
    /// why: the track every train holds, gathered once for the whole list.
    held: Held<TrainId>,
}

pub fn actions_due(reader: Reader<'_>, entrants: &[Entrant<'_>]) -> Vec<ActionDueView> {
    let outlook = Outlook {
        reader,
        held: train_keys(reader.graph, &reader.state.trains),
    };
    let on_railway = reader.state.trains.iter().filter_map(|train| {
        let seconds = within_horizon(seconds_to_act(&outlook, train))?;
        let action = ActionDueView {
            headcode: train.headcode.clone(),
            due: due_in(seconds),
            place: ActionPlace::Train { train_id: train.id },
            delayed: whole_minutes(train.delay_s) > 0.0,
        };
        Some((seconds, action))
    });
    let entering = entrants.iter().filter_map(|entrant| {
        let seconds = within_horizon(seconds_to_enter_and_act(&outlook, entrant))?;
        let action = ActionDueView {
            headcode: repeat_headcode(entrant.service, entrant.run.repeat),
            due: due_in(seconds),
            place: ActionPlace::Exit(entrant.start.rear),
            delayed: false,
        };
        Some((seconds, action))
    });
    let mut due: Vec<(f64, ActionDueView)> = on_railway.chain(entering).collect();
    due.sort_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    due.truncate(MAX_ACTIONS);
    due.into_iter().map(|(_, action)| action).collect()
}

fn within_horizon(seconds: Option<f64>) -> Option<f64> {
    seconds.filter(|&seconds| seconds < HORIZON_S)
}

fn due_in(seconds: f64) -> Due {
    if seconds < NOW_S {
        Due::Now
    } else {
        Due::Minutes((seconds / 60.0).floor())
    }
}

/// why: already dealt with, or beyond the signaller's help.
fn needs_nothing(train: &Train) -> bool {
    let called_on = train.calling_on || train.allowed_call_on_node.is_some();
    let settled = match &train.control {
        TrainControl::Signaller { order, .. } => *order == SignallerOrder::Stop,
        TrainControl::Timetable => train.working.done,
    };
    called_on || settled || (train.speed == 0.0 && !has_power(train))
}

/// why: one already under signaller control has had the attention it needs.
fn awaits_repair(train: &Train) -> bool {
    train.failed && train.speed <= 0.0 && train.control == TrainControl::Timetable
}

/// why: `None` when the train needs nothing from the signaller.
fn seconds_to_act(outlook: &Outlook<'_>, train: &Train) -> Option<f64> {
    let time = outlook.reader.state.time;
    if is_wrecked(train) || train.status == TrainStatus::Spad || awaits_repair(train) {
        return Some(0.0);
    }
    if needs_nothing(train) {
        return None;
    }
    let mut working = train.working.clone();
    let mut from = time;
    if train.status == TrainStatus::Dwelling {
        let leaves = leave(outlook.reader, &mut working)?;
        if train.wait == Some(WaitReason::Train) {
            return None;
        }
        from = numbers::max(time, leaves);
    } else if matches!(train.wait, Some(WaitReason::Train | WaitReason::Buffers)) {
        return Some(0.0);
    }
    Some(time_at_red(outlook, train, working, from)? - time)
}

fn seconds_to_enter_and_act(outlook: &Outlook<'_>, entrant: &Entrant<'_>) -> Option<f64> {
    let Reader { graph, state, .. } = outlook.reader;
    let Entrant {
        run,
        service,
        start,
        due,
    } = entrant;
    let from = numbers::max(*due, state.time);
    let position = start_position(graph, &state.lies, start.rear, start.front)?;
    let spec = service.train.as_ref()?;
    let mut train = train_for_run(NOT_ENTERED, run, service, spec, from);
    train.segs = position.segs;
    train.front_m = position.front_m;
    if start.signaller_control {
        train.control = starting_under_signaller(SignallerOrder::Move);
    }
    if train.segs.iter().any(|&seg| is_held(outlook, &train, seg)) {
        return None;
    }
    let working = train.working.clone();
    Some(time_at_red(outlook, &train, working, from)? - state.time)
}

fn is_held(outlook: &Outlook<'_>, train: &Train, seg: Seg) -> bool {
    let holder = outlook.held.get(occ_key_of(outlook.reader.graph, seg));
    holder.is_some_and(|holder| holder != train.id)
}

/// why: a signal in an automatic route clears by itself, as the train or crossing ahead of it does. One that has failed does not.
fn clears_itself(state: &SimState, signal: Seg) -> bool {
    !has_failed(state, signal.node)
        && state
            .routes
            .iter()
            .any(|route| route.kind == RouteKind::Auto && route.segs.contains(&signal))
}

#[derive(Clone, Copy)]
struct Call<'a> {
    stop: &'a Stop,
    index: usize,
}

struct RunToRed<'a> {
    distance_m: f64,
    /// why: a plain mean over the cells, whatever their lengths, as RailOS takes it.
    mean_limit_ms: f64,
    /// Each call on the way, and how far off it is.
    calls: Vec<(Call<'a>, f64)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Obstacle {
    Red,
    /// why: anything that ends the run without the signaller being needed.
    Other,
}

/// why: `None` when the way is clear.
fn what_stops_at(outlook: &Outlook<'_>, train: &Train, next: Option<Seg>) -> Option<Obstacle> {
    let Some(next) = next else {
        return Some(Obstacle::Other);
    };
    let Reader { graph, state, .. } = outlook.reader;
    let allowed_red_signal_node = match train.control {
        TrainControl::Signaller {
            allowed_red_signal_node,
            ..
        } => allowed_red_signal_node,
        TrainControl::Timetable => None,
    };
    if is_red_against(graph, state, allowed_red_signal_node, next) {
        return Some(if clears_itself(state, next) {
            Obstacle::Other
        } else {
            Obstacle::Red
        });
    }
    is_held(outlook, train, next).then_some(Obstacle::Other)
}

/// why: `None` when no red signal is the next thing to stop the train for good. It
/// leaves the railway, runs out of track, comes up behind another train, or has
/// more to do at a stop first.
fn run_to_red<'a>(
    outlook: &Outlook<'a>,
    train: &Train,
    mut working: TrainWorking,
) -> Option<RunToRed<'a>> {
    let reader = outlook.reader;
    let Reader { graph, state, .. } = reader;
    let mut calls = Vec::new();
    let mut seg = train.segs.last().copied();
    let mut distance_m = -train.front_m;
    let mut limits = 0.0;
    let mut cells = 0.0;
    // why: a train can circle a loop with no red signal in it for ever.
    for _ in 0..graph.nodes.0.len() * 2 {
        let here = seg?;
        cells += 1.0;
        distance_m += seg_length(graph, here);
        limits += speed_limit(graph, state, here);
        let next = next_seg(graph, &state.lies, here);
        if let Some(due) = call_due(reader, &train.control, &working, here, next) {
            calls.push((due, distance_m));
            // why: when it leaves does not matter yet, only whether it does.
            leave_after(reader, &mut working, due, 0.0)?;
        }
        match what_stops_at(outlook, train, next) {
            Some(Obstacle::Other) => return None,
            Some(Obstacle::Red) => {
                return Some(RunToRed {
                    distance_m,
                    mean_limit_ms: limits / cells,
                    calls,
                });
            }
            None => seg = next,
        }
    }
    None
}

/// why: RailOS's own estimates, found by experiment, so a train just setting off is not taken to crawl all the way.
fn average_speed(train: &Train, run: &RunToRed<'_>) -> f64 {
    let top_speed = effective_max_speed(train);
    if matches!(train.control, TrainControl::Signaller { .. }) {
        return top_speed;
    }
    let km = run.distance_m / 1000.0;
    let kmh = if run.calls.is_empty() {
        60.0 + 44.0 * numbers::max(0.0, km).sqrt()
    } else {
        44.0 + 8.75 * (km / run.calls.len() as f64)
    };
    let allowed = numbers::min(kmh / 3.6, run.mean_limit_ms);
    numbers::min(numbers::max(allowed, MIN_SPEED_KMH / 3.6), top_speed)
}

/// why: the train's working is worked through on the way, so this is given one of its own.
fn time_at_red(
    outlook: &Outlook<'_>,
    train: &Train,
    mut working: TrainWorking,
    from: SimTime,
) -> Option<SimTime> {
    let run = run_to_red(outlook, train, working.clone())?;
    let speed = average_speed(train, &run);
    let mut time = from;
    let mut distance_m = 0.0;
    for (call, call_distance_m) in run.calls {
        time += (call_distance_m - distance_m) / speed;
        distance_m = call_distance_m;
        time = leave_after(outlook.reader, &mut working, call, time)?;
    }
    Some(time + (run.distance_m - distance_m) / speed)
}

/// why: `None` when the train does not call where this track ends.
fn call_due<'a>(
    reader: Reader<'a>,
    control: &TrainControl,
    working: &TrainWorking,
    seg: Seg,
    next: Option<Seg>,
) -> Option<Call<'a>> {
    if matches!(control, TrainControl::Signaller { .. }) {
        return None;
    }
    let here = location_of(reader.graph, Some(seg))?;
    if location_of(reader.graph, next) == Some(here) {
        return None;
    }
    let due = next_stop(actions_of(reader.services, working), working.index)?;
    (due.stop.location == here).then_some(Call {
        stop: due.stop,
        index: due.index,
    })
}

/// why: `None` when it has more to do there than leave.
fn leave_after(
    reader: Reader<'_>,
    working: &mut TrainWorking,
    call: Call<'_>,
    time: SimTime,
) -> Option<SimTime> {
    working.index = call.index;
    working.extra_dwell = 0.0;
    arrive_at(working, call.stop, time);
    leave(reader, working)
}

fn leave(reader: Reader<'_>, working: &mut TrainWorking) -> Option<SimTime> {
    let departure = expected_departure(reader, working)?;
    working.index = departure.index;
    Some(departure.time)
}
