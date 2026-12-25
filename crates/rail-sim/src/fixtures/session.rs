//! An engine that checks the interlocking after everything it is asked.

use std::ops::{Deref, DerefMut};

use rail_core::map::RailMap;
use rail_core::timetable::{Cell, Timetable, TrainSpec};

use super::{TRAIN, timetable};
use crate::engine::{Engine, EngineOptions};
use crate::invariants::{InvariantOptions, check_invariants};
use crate::route_lock::lock_required;
use crate::routes::release_under;
use crate::trains::{start_position, train_from_spec};
use crate::types::{CommandResult, Route, SimCommand, SimState, Train, TrainId, TrainWorking};

/// why: the scenario tests build engines through this, so every command and
/// every `advance` they make is checked too. Switch moves are only checked per
/// command: across a long `advance` a route can commit, release and another
/// commit, which the per-step property checks instead.
pub(crate) struct Session(Engine);

impl Session {
    pub fn new(options: EngineOptions<'_>) -> Self {
        Self(Engine::new(options).unwrap())
    }

    pub fn handle(&mut self, command: SimCommand) -> CommandResult {
        let before = self.state().clone();
        let options = InvariantOptions::after(self.graph(), &command);
        let result = self.0.handle(command);
        self.assert_clean(Some(&before), options);
        result
    }

    pub fn advance(&mut self, seconds: f64) {
        self.0.advance(seconds);
        self.assert_clean(None, InvariantOptions::default());
    }

    fn assert_clean(&self, before: Option<&SimState>, options: InvariantOptions) {
        let broken = check_invariants(&self.0, before, options);
        assert!(broken.is_empty(), "interlocking broken: {broken:#?}");
    }

    /// Puts a train straight onto the railway, outside any timetable.
    pub fn add_train(&mut self, rear: Cell, front: Cell) -> TrainId {
        self.add_train_as(rear, front, &TRAIN)
    }

    pub fn add_train_as(&mut self, rear: Cell, front: Cell, spec: &TrainSpec) -> TrainId {
        let position = start_position(self.graph(), &self.state().lies, rear, front);
        let position = position.expect("cannot place a train there");
        let state = self.0.state_mut();
        let id = TrainId(state.next_train_id);
        state.next_train_id += 1;
        let working = TrainWorking {
            service: "1A01".to_owned(),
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
        let mut train = train_from_spec(id, "1A01", "", spec, working);
        train.segs = position.segs;
        train.front_m = position.front_m;
        state.trains.push(train);
        release_under(state, id);
        id
    }

    pub fn train(&self, id: TrainId) -> &Train {
        &self.state().trains[id]
    }

    pub fn train_mut(&mut self, id: TrainId) -> &mut Train {
        &mut self.0.state_mut().trains[id]
    }

    /// Whether cancelling all of `route` now would need a lock.
    pub fn needs_lock(&self, route: &Route) -> bool {
        lock_required(self.graph(), self.state(), route, &route.segs, 0)
    }

    /// The cell a train's front is in.
    pub fn front_cell(&self, id: TrainId) -> Cell {
        let front = self.train(id).segs.last().unwrap();
        self.graph()[front.node].cell
    }
}

impl Deref for Session {
    type Target = Engine;

    fn deref(&self) -> &Engine {
        &self.0
    }
}

/// why: for `state_mut` and the drains. What moves the session on goes through the checks above.
impl DerefMut for Session {
    fn deref_mut(&mut self) -> &mut Engine {
        &mut self.0
    }
}

/// A new session on a railway with no services.
pub(crate) fn session(map: &RailMap) -> Session {
    session_with(map, timetable(Vec::new()))
}

pub(crate) fn session_with(map: &RailMap, timetable: Timetable) -> Session {
    Session::new(EngineOptions::new(map, timetable))
}
