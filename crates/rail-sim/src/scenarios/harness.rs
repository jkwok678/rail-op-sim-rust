//! Plays a scenario one step at a time, and checks the interlocking after each.

use std::collections::BTreeSet;

use rail_core::timetable::Service;

use super::operations::{LockAhead, Op, Scenario, train_command};
use super::railways::{Entry, protected_ahead};
use crate::chances::{ByLevel, Chances, RAILOS_CHANCES};
use crate::clock::SIM_DT;
use crate::disruptions::DisruptionLevel;
use crate::engine::{Engine, EngineOptions};
use crate::fixtures::{TRAIN, timetable};
use crate::graph::{RailGraph, is_facing_signal, seg_length};
use crate::invariants::{InvariantOptions, check_invariants, failed_since};
use crate::occupancy::{holder_of, lies_against, next_seg, train_keys};
use crate::route_lock::lock_required;
use crate::trains::{is_wrecked, start_position, train_from_spec};
use crate::types::{
    BarrierState, RunState, SimCommand, SimState, Train, TrainId, TrainStatus, TrainWorking,
};
use rail_core::track::TrackKind;

/// why: how long to wait, in steps, for a train to run up to the route.
const LOCK_WAIT_STEPS: u32 = 600;

/// why: true when the next signal ahead is red and full brakes will not stop the train before it. One step's run is added, because brakes only bite from the next step.
fn cannot_stop_at_red(graph: &RailGraph, state: &SimState, train: &Train) -> bool {
    let Some(&front) = train.segs.last().filter(|_| train.speed > 0.0) else {
        return false;
    };
    let speed = train.speed;
    let needed = (speed * speed) / (2.0 * train.brake_rate) + speed * SIM_DT;
    let mut seg = front;
    let mut distance = seg_length(graph, seg) - train.front_m;
    while distance <= needed {
        let Some(next) = next_seg(graph, &state.lies, seg) else {
            return false;
        };
        if is_facing_signal(graph, next) {
            return state.aspects[next.node] == 0;
        }
        distance += seg_length(graph, next);
        seg = next;
    }
    false
}

/// why: true when the front has gone into another cell, so this train is the one that ran into something.
fn moved_on(before: Option<&Train>, after: &Train) -> bool {
    let was = before.and_then(|train| train.segs.last());
    was.is_none() || after.segs.is_empty() || was != after.segs.last()
}

pub(super) struct Harness {
    pub engine: Engine,
    safe: bool,
    ops: usize,
    /// why: trains that a cancelled route left too close to a red signal to stop.
    excused: BTreeSet<TrainId>,
    /// why: trains that have run past a signal at clear, so from there on a route is meant to look after them.
    signalled: BTreeSet<TrainId>,
    /// why: once an excused train has passed a red signal, or two have met off any route, a train is where no route expects it, so later trouble proves nothing.
    pub disrupted: bool,
    /// why: lets a test confirm that random play reaches the crossings it is meant to exercise.
    pub hand_lowered: bool,
    /// why: lets a test confirm that play with failures on really has some, and goes on after them.
    pub failures: usize,
    pub steps_after_failure: usize,
    pub signals_failed_by_route: usize,
    pub signals_failed_under_train: usize,
}

impl Harness {
    fn new(engine: Engine, safe: bool) -> Result<Self, String> {
        let mut harness = Self {
            engine,
            safe,
            ops: 0,
            excused: BTreeSet::new(),
            signalled: BTreeSet::new(),
            disrupted: false,
            hand_lowered: false,
            failures: 0,
            steps_after_failure: 0,
            signals_failed_by_route: 0,
            signals_failed_under_train: 0,
        };
        harness.excuse_trains_cut_off(false);
        harness.assert_clean(None, InvariantOptions::default(), "setup")?;
        Ok(harness)
    }

    fn apply(&mut self, op: &Op) -> Result<(), String> {
        self.ops += 1;
        let (graph, state) = (self.engine.graph(), self.engine.state());
        let command = match op {
            Op::LockAhead(op) => return self.lock_ahead(*op),
            Op::Advance { steps } => {
                for _ in 0..*steps {
                    self.step("advance")?;
                    if self.engine.state().run != RunState::Running {
                        break;
                    }
                }
                return Ok(());
            }
            Op::Command(command) => command.clone(),
            Op::CancelInRoute(op) => op.command(graph, state),
            Op::Train { order, pick } => train_command(state, *order, *pick),
        };
        self.send(command)
    }

    fn send(&mut self, command: SimCommand) -> Result<(), String> {
        let prev = self.engine.state().clone();
        let options = InvariantOptions::after(self.engine.graph(), &command);
        let result = self.engine.handle(command.clone());
        let cancelled = result.ok && matches!(command, SimCommand::CancelRoute { .. });
        self.excuse(&prev, cancelled);
        self.assert_clean(Some(&prev), options, &format!("{command:?}"))?;
        self.count_failures(&prev);
        self.close_messages();
        Ok(())
    }

    fn step(&mut self, during: &str) -> Result<(), String> {
        let prev = self.engine.state().clone();
        self.engine.advance(SIM_DT);
        if self.failures > 0 {
            self.steps_after_failure += 1;
        }
        self.count_failures(&prev);
        self.excuse(&prev, false);
        self.assert_clean(Some(&prev), InvariantOptions::default(), during)?;
        self.close_messages();
        Ok(())
    }

    /// why: a repair in the same step would hide one if only their number were compared.
    fn count_failures(&mut self, prev: &SimState) {
        let (graph, state) = (self.engine.graph(), self.engine.state());
        for failure in failed_since(prev, state) {
            self.failures += 1;
            if graph[failure.node].kind != TrackKind::Signal {
                continue;
            }
            let mut under_trains = state.trains.iter().flat_map(|train| &train.segs);
            if under_trains.any(|seg| seg.node == failure.node) {
                self.signals_failed_under_train += 1;
            } else {
                self.signals_failed_by_route += 1;
            }
        }
    }

    /// why: an open message holds the clock and refuses every command, so play would prove nothing after the first.
    fn close_messages(&mut self) {
        let open: Vec<i64> = self.engine.state().messages.iter().map(|m| m.id).collect();
        for id in open {
            self.engine.handle(SimCommand::Acknowledge { id });
        }
    }

    fn lock_ahead(&mut self, op: LockAhead) -> Result<(), String> {
        self.send(op.route(self.engine.graph(), self.engine.state()))?;
        for _ in 0..LOCK_WAIT_STEPS {
            let (graph, state) = (self.engine.graph(), self.engine.state());
            if state.run != RunState::Running {
                break;
            }
            let mut routes = state.routes.iter();
            let close = routes.find(|route| lock_required(graph, state, route, &route.segs, 0));
            if let Some(first) = close.and_then(|route| route.segs.first()) {
                let at = graph[first.node].cell;
                return self.send(SimCommand::CancelRoute { at, lock: true });
            }
            self.step("the wait to lock a route")?;
        }
        Ok(())
    }

    fn excuse(&mut self, prev: &SimState, route_cancelled: bool) {
        if self.safe {
            self.excuse_trains_cut_off(route_cancelled);
            self.excuse_unsignalled_wrecks(prev);
        }
    }

    /// why: a train that runs into a route from the wrong end cancels it, as in
    /// RailOS, and its signals drop to red at once. RailOS also cancels a route
    /// without a lock when the only train near it is not on a route that leads
    /// there. A train too close to a signal then passes it, which is the
    /// railway's rule and not a fault. Every other SPAD still fails the safe
    /// property.
    fn excuse_trains_cut_off(&mut self, by_signaller: bool) {
        let lines = self.engine.drain_log();
        let by_train = |text: &str| text.ends_with("the route was cancelled");
        let cancelled = by_signaller || lines.iter().any(|line| by_train(&line.text));
        let (graph, state) = (self.engine.graph(), self.engine.state());
        for train in &state.trains {
            if cancelled && cannot_stop_at_red(graph, state, train) {
                self.excused.insert(train.id);
            }
            if !self.excused.contains(&train.id) {
                continue;
            }
            if train.status == TrainStatus::Spad {
                self.disrupted = true;
            } else if train.speed == 0.0 {
                self.excused.remove(&train.id);
            }
        }
    }

    /// why: as in RailOS, a train obeys signals and nothing else. One that no
    /// signal has let on, or that has run off the end of its route, runs into a
    /// train ahead and through points set against it. That is the railway's rule.
    /// A train that a signal let onto a route must still never come to harm
    /// there, and none may meet road traffic.
    fn excuse_unsignalled_wrecks(&mut self, prev: &SimState) {
        let (graph, state) = (self.engine.graph(), self.engine.state());
        let before = |train: &Train| prev.trains.find(train.id);
        let front = |train: &Train| train.segs.last().copied();
        let ran_into: Vec<&Train> = state
            .trains
            .iter()
            .filter(|train| is_wrecked(train) && before(train).is_some_and(|b| !is_wrecked(b)))
            .filter(|train| train.status == TrainStatus::Derailed || moved_on(before(train), train))
            .collect();
        let protected_here = |train: &Train| {
            let mut routes = prev.routes.iter().flat_map(|route| &route.segs);
            self.signalled.contains(&train.id)
                && front(train).is_some_and(|front| routes.any(|seg| *seg == front))
        };
        let on_crossing =
            |train: &Train| front(train).is_some_and(|seg| graph[seg.node].crossing.is_some());
        // why: a stray that comes into a cell the train is in, or was in as the step began, is the one at fault, whether head on or from behind.
        let met_stray = |train: &Train| {
            let was = before(train).into_iter().flat_map(|before| &before.segs);
            let held: Vec<_> = train.segs.iter().chain(was).map(|seg| seg.node).collect();
            ran_into.iter().any(|other| {
                other.id != train.id
                    && !protected_here(other)
                    && front(other).is_some_and(|seg| held.contains(&seg.node))
            })
        };
        let at_fault =
            |train: &&Train| (protected_here(train) && !met_stray(train)) || on_crossing(train);
        if !ran_into.is_empty() && !ran_into.iter().any(at_fault) {
            self.disrupted = true;
        }
        for train in &state.trains {
            let Some(front) = front(train) else { continue };
            let passed = !is_wrecked(train) && moved_on(before(train), train);
            if passed && is_facing_signal(graph, front) {
                self.signalled.insert(train.id);
            }
        }
    }

    fn assert_clean(
        &mut self,
        prev: Option<&SimState>,
        options: InvariantOptions,
        during: &str,
    ) -> Result<(), String> {
        let options = InvariantOptions {
            safe: self.safe && !self.disrupted,
            ..options
        };
        let broken = check_invariants(&self.engine, prev, options);
        let state = self.engine.state();
        let mut crossings = state.crossings.iter();
        self.hand_lowered |= crossings.any(|c| c.manual && c.barriers == BarrierState::Down);
        if broken.is_empty() {
            return Ok(());
        }
        let (ops, broken) = (self.ops, broken.join("\n  "));
        let time = state.time;
        Err(format!(
            "after op {ops} ({during}) at t={time:.1}:\n  {broken}"
        ))
    }
}

/// why: placements that do not fit, or that would overlap a train already placed, are skipped rather than discarded.
fn place_trains(engine: &mut Engine, placed: &[Entry], safe: bool) {
    for entry in placed {
        let (graph, state) = (engine.graph(), engine.state());
        let Some(position) = start_position(graph, &state.lies, entry.rear, entry.front) else {
            continue;
        };
        let taken = train_keys(graph, &state.trains);
        // why: a service is never started against points, and part of the train would already be through them.
        let fits = position.segs.iter().all(|&seg| {
            holder_of(graph, &taken, seg).is_none() && !lies_against(graph, &state.lies, seg)
        });
        if !fits || (safe && !protected_ahead(graph, &state.lies, &position.segs)) {
            continue;
        }
        let state = engine.state_mut();
        let id = state.next_train_id;
        state.next_train_id += 1;
        let headcode = format!("9Z{id:02}");
        let working = TrainWorking {
            service: headcode.clone(),
            repeat: 0,
            index: 0,
            at: None,
            arrived_at: None,
            last_action_at: 0.0,
            release_at: None,
            extra_dwell: 0.0,
            held_reported: false,
            done: false,
        };
        let mut train = train_from_spec(TrainId(id), headcode, "", &TRAIN, working);
        train.segs = position.segs;
        train.front_m = position.front_m;
        state.trains.push(train);
    }
}

const fn at_every_level(one_in: f64) -> ByLevel {
    ByLevel {
        minor: one_in,
        moderate: one_in,
        major: one_in,
    }
}

/// why: one in a few, so points and signals fail in a short run and also work in it. Restrictions come every other minute, the most the rules allow.
const FAILING_CHANCES: Chances = Chances {
    points: at_every_level(3.0),
    signal: at_every_level(4.0),
    track_days: at_every_level(0.0),
    ..RAILOS_CHANCES
};

/// why: with a `failing_seed`, points and signals fail often, and that seed says when.
pub(super) fn run_scenario(
    scenario: &Scenario,
    safe: bool,
    failing_seed: Option<u32>,
) -> Result<Harness, String> {
    let services: Vec<Service> = (1..)
        .zip(&scenario.workings)
        .map(|(i, working)| working.service(&format!("1A{i:02}")))
        .collect();
    let map = (scenario.railway.make)();
    let mut engine = Engine::new(EngineOptions {
        map: &map,
        timetable: timetable(services),
        snapshot: None,
        seed: failing_seed.unwrap_or(0),
        chances: FAILING_CHANCES,
    })
    .unwrap();
    if failing_seed.is_some() {
        let mode = DisruptionLevel::Major;
        engine.handle(SimCommand::SetFailureMode { mode });
    }
    place_trains(&mut engine, &scenario.placed, safe);
    engine.handle(SimCommand::SetSpeed { speed: 1.0 });
    if scenario.running {
        engine.handle(SimCommand::Run);
    }
    let mut harness = Harness::new(engine, safe)?;
    for op in &scenario.ops {
        harness.apply(op)?;
    }
    Ok(harness)
}
