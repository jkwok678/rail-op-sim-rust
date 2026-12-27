//! One session: commands and seconds go in, a view and a log come out.
//!
//! why: no I/O. A host feeds commands and timetable seconds and reads a view
//! back, so the same session does not depend on where it runs.

mod commands;
mod events;
mod step;

use indexmap::IndexMap;
use rail_core::map::RailMap;
use rail_core::timetable::{ServiceRef, SimTime, Timetable};

use crate::chances::{Chances, RAILOS_CHANCES};
use crate::clock::SIM_DT;
use crate::context::{Reader, RunnerContext};
use crate::crossings::initial_crossings;
use crate::disruptions::DisruptionLevel;
use crate::graph::{NodeId, PerNode, RailGraph, build_graph};
use crate::lateness::MaxLatenessTracker;
use crate::log::PerformanceLog;
use crate::messages::{acknowledge, is_held};
use crate::random::seed_random;
use crate::routes::release_under;
use crate::service_index::{ServiceIndex, index_services};
use crate::signalling::{AspectInputs, RED};
use crate::snapshot::{
    EngineSnapshot, InvalidSnapshotError, SNAPSHOT_LOG_LIMIT, check_snapshot_fits, take_snapshot,
};
use crate::speed_restrictions::plain_track_of;
use crate::timetable::{expand_runs, run_due, train_timetable_rows};
use crate::types::{
    CommandResult, Counters, LogLine, MaxLateness, RunState, SimCommand, SimState, TrainId,
    TrainTimetableRow, Trains,
};
use crate::view::{ViewChangeTracker, build_view};
use crate::view_types::{SimView, SimViewChanges};

pub struct EngineOptions<'a> {
    pub map: &'a RailMap,
    pub timetable: Timetable,
    /// why: resumes a saved session on the same railway and timetable instead of starting at prestart.
    pub snapshot: Option<EngineSnapshot>,
    /// why: for a new session's random events. A resumed one carries on with the generator it was saved with.
    pub seed: u32,
    /// why: only tests change these, as RailOS's own are too rare to meet.
    pub chances: Chances,
}

impl<'a> EngineOptions<'a> {
    /// A new session, with RailOS's own chances.
    pub fn new(map: &'a RailMap, timetable: Timetable) -> Self {
        Self {
            map,
            timetable,
            snapshot: None,
            seed: 0,
            chances: RAILOS_CHANCES,
        }
    }
}

/// Every line this engine has.
///
/// why: the snapshot and the panel keep only the latest lines, and a file of the log wants them all.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FullLog<'a> {
    pub lines: &'a [LogLine],
    /// why: true when the session was resumed from a snapshot that had already lost its first lines.
    pub cut: bool,
}

pub struct Engine {
    graph: RailGraph,
    timetable: Timetable,
    services: ServiceIndex,
    chances: Chances,
    plain_track: Vec<NodeId>,
    state: SimState,
    log: PerformanceLog,
    /// why: true when the snapshot this was resumed from had already lost its first lines.
    log_cut: bool,
    max_lateness: MaxLatenessTracker,
    changes: ViewChangeTracker,
    /// why: kept off `SimState`, so a resumed session works its aspects out afresh.
    aspect_inputs: Option<AspectInputs>,
    /// why: kept off `SimState`, so a resumed session builds each run's due time afresh.
    run_due: Vec<SimTime>,
    drained: usize,
    version: u64,
    /// why: keyed by train, so a working whose rows have not changed is not sent again.
    sent_workings: IndexMap<TrainId, (ServiceRef, i64)>,
}

fn initial_state(graph: &RailGraph, timetable: &Timetable, seed: u32) -> SimState {
    let nodes = &graph.nodes.0;
    SimState {
        time: timetable.start_time,
        carry: 0.0,
        run: RunState::Prestart,
        speed: 1.0,
        lies: PerNode(nodes.iter().map(|node| node.default_lie).collect()),
        aspects: PerNode(vec![RED; nodes.len()]),
        calling_on_signals: Vec::new(),
        crossings: initial_crossings(graph),
        routes: Vec::new(),
        pending: None,
        locked_routes: Vec::new(),
        departures: Vec::new(),
        next_route_id: 1,
        trains: Trains::default(),
        next_train_id: 1,
        runs: expand_runs(timetable),
        taken_over: Some(Vec::new()),
        counters: Counters::default(),
        random: seed_random(seed),
        messages: Vec::new(),
        next_message_id: 1,
        delay_mode: DisruptionLevel::None,
        last_delay_at: None,
        train_failure_hours: 0.0,
        failure_mode: DisruptionLevel::None,
        failures: Vec::new(),
        track_checked_at: timetable.start_time,
    }
}

/// why: a resumed session comes back paused, so the clock does not run on
/// before the signaller has seen the panel again.
fn resumed_state(mut state: SimState) -> SimState {
    if state.run == RunState::Running {
        state.run = RunState::Paused;
    }
    // why: sessions saved before routes were taken away under a train still hold the cells it stands on.
    for train in state.trains.ids() {
        release_under(&mut state, train);
    }
    state
}

impl Engine {
    /// Fails only for a snapshot that belongs to another railway.
    pub fn new(options: EngineOptions<'_>) -> Result<Self, InvalidSnapshotError> {
        let EngineOptions {
            map,
            timetable,
            snapshot,
            seed,
            chances,
        } = options;
        let graph = build_graph(map);
        let services = index_services(&timetable);
        let mut log = PerformanceLog::new();
        let (state, carried, log_cut) = match snapshot {
            Some(snapshot) => {
                check_snapshot_fits(&graph, &snapshot)?;
                log.lines = snapshot.log;
                let state = resumed_state(snapshot.state);
                (state, snapshot.max_lateness, snapshot.log_cut)
            }
            None => {
                let state = initial_state(&graph, &timetable, seed);
                (state, MaxLateness::default(), false)
            }
        };
        let mut max_lateness = MaxLatenessTracker::new(carried);
        let reader = Reader {
            graph: &graph,
            state: &state,
            services: &services,
        };
        let changes = ViewChangeTracker::new(reader, max_lateness.update(&log.lines));
        Ok(Self {
            plain_track: plain_track_of(&graph),
            run_due: run_due(&state.runs, &services),
            graph,
            timetable,
            services,
            chances,
            state,
            log,
            log_cut,
            max_lateness,
            changes,
            aspect_inputs: None,
            drained: 0,
            version: 0,
            sent_workings: IndexMap::new(),
        })
    }

    pub fn graph(&self) -> &RailGraph {
        &self.graph
    }

    pub fn timetable(&self) -> &Timetable {
        &self.timetable
    }

    pub fn state(&self) -> &SimState {
        &self.state
    }

    /// why: equal versions mean an equal view, so the host can skip a redraw.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn max_lateness(&self) -> &MaxLateness {
        self.max_lateness.greatest()
    }

    /// Whether a snapshot taken now would be without the first lines of the log.
    pub fn log_cut(&self) -> bool {
        self.log_cut || self.log.lines.len() > SNAPSHOT_LOG_LIMIT
    }

    pub fn handle(&mut self, command: SimCommand) -> CommandResult {
        self.version += 1;
        if let SimCommand::Acknowledge { id } = command {
            return acknowledge(&mut self.state, id);
        }
        if is_held(&self.state) {
            return CommandResult::refused("Close the message first.");
        }
        let result = commands::handle(&mut self.context(), &command);
        self.settle();
        result
    }

    /// `seconds` is timetable time, used up in steps of `SIM_DT`.
    pub fn advance(&mut self, seconds: f64) {
        if self.state.run != RunState::Running || is_held(&self.state) {
            return;
        }
        self.state.carry += seconds;
        while self.state.carry >= SIM_DT - 1e-9 {
            self.state.carry -= SIM_DT;
            self.version += 1;
            step::step(&mut self.context());
            self.settle();
            // why: time left over when a message stops the clock is dropped, or it would run in one go once the message is closed.
            if is_held(&self.state) {
                self.state.carry = 0.0;
            }
        }
    }

    pub fn view(&self) -> SimView {
        build_view(self.reader(), self.max_lateness.greatest())
    }

    /// why: a steady section is left out when it is the same as at the last call,
    /// or as when the engine was made. A client starts from `view()`.
    pub fn drain_changes(&mut self) -> SimViewChanges {
        let reader = Reader {
            graph: &self.graph,
            state: &self.state,
            services: &self.services,
        };
        self.changes.drain(reader, self.max_lateness.greatest())
    }

    /// The lines since the last call, oldest first.
    pub fn drain_log(&mut self) -> Vec<LogLine> {
        let lines = self.log.lines.iter().skip(self.drained).cloned().collect();
        self.drained = self.log.lines.len();
        lines
    }

    /// The rows of each working that changed since the last call, and of every working on the first.
    ///
    /// why: the rows never change, so those of a working already sent are not sent again.
    pub fn drain_timetables(&mut self) -> IndexMap<TrainId, Vec<TrainTimetableRow>> {
        let mut rows = IndexMap::new();
        for train in &self.state.trains {
            let working = (train.working.service.clone(), train.working.repeat);
            if self.sent_workings.get(&train.id) != Some(&working) {
                self.sent_workings.insert(train.id, working);
                rows.insert(train.id, train_timetable_rows(self.reader(), train));
            }
        }
        let trains = &self.state.trains;
        self.sent_workings
            .retain(|&train, _| trains.find(train).is_some());
        rows
    }

    /// why: everything needed to resume this session later, including the log already shown.
    pub fn snapshot(&self) -> EngineSnapshot {
        let greatest = self.max_lateness.greatest();
        take_snapshot(&self.state, &self.log.lines, greatest, self.log_cut)
    }

    pub fn full_log(&self) -> FullLog<'_> {
        FullLog {
            lines: &self.log.lines,
            cut: self.log_cut,
        }
    }

    fn reader(&self) -> Reader<'_> {
        Reader {
            graph: &self.graph,
            state: &self.state,
            services: &self.services,
        }
    }

    pub(crate) fn context(&mut self) -> RunnerContext<'_> {
        RunnerContext {
            graph: &self.graph,
            state: &mut self.state,
            services: &self.services,
            log: &mut self.log,
            chances: &self.chances,
            plain_track: &self.plain_track,
            aspect_inputs: &mut self.aspect_inputs,
            run_due: &self.run_due,
        }
    }

    /// Ends a step or a command.
    fn settle(&mut self) {
        self.state.trains.forget_gone();
        self.max_lateness.update(&self.log.lines);
    }

    /// why: for tests that put a session where no command can. It bypasses the rules.
    #[cfg(test)]
    pub(crate) fn state_mut(&mut self) -> &mut SimState {
        &mut self.state
    }
}

#[cfg(test)]
mod tests;
