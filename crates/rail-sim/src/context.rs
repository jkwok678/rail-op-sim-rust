//! What every rule of the engine works with.

use rail_core::timetable::SimTime;

use crate::chances::Chances;
use crate::graph::{NodeId, RailGraph};
use crate::log::{LineMark, PerformanceLog, TimedKind};
use crate::service_index::ServiceIndex;
use crate::signalling::AspectInputs;
use crate::types::SimState;

/// The session being run, borrowed for one step or command.
///
/// why: `graph` and `services` are shared borrows for all of `'a`, so what is
/// taken out of them can be held while `state` changes: `let graph = ctx.graph;`.
pub struct RunnerContext<'a> {
    pub graph: &'a RailGraph,
    pub state: &'a mut SimState,
    pub services: &'a ServiceIndex,
    pub log: &'a mut PerformanceLog,
    pub chances: &'a Chances,
    /// why: the railway never changes, so what a speed restriction can fall on is found once.
    pub plain_track: &'a [NodeId],
    /// why: kept off the state, so a resumed session works its aspects out afresh.
    pub aspect_inputs: &'a mut Option<AspectInputs>,
    /// why: kept off the state, so a resumed session builds each run's due time afresh.
    pub run_due: &'a [SimTime],
}

/// The session as something that only asks about it sees it.
///
/// What only reads, such as `next_entrants` and `build_view`, takes this by
/// value: `ctx.reader()`.
///
/// why: a view is built from a shared borrow of the engine, which cannot lend
/// the state to be changed as a `RunnerContext` needs.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub graph: &'a RailGraph,
    pub state: &'a SimState,
    pub services: &'a ServiceIndex,
}

impl RunnerContext<'_> {
    pub fn reader(&self) -> Reader<'_> {
        Reader {
            graph: self.graph,
            state: self.state,
            services: self.services,
        }
    }

    /// Logs a line at the present time.
    pub fn info(&mut self, text: impl Into<String>, mark: LineMark) {
        self.log.info(self.state.time, text, mark);
    }

    /// Logs something booked, with how late it was, and counts it.
    pub fn timed(
        &mut self,
        booked: SimTime,
        text: impl Into<String>,
        kind: TimedKind,
        mark: LineMark,
    ) {
        let state = &mut *self.state;
        self.log
            .timed(&mut state.counters, state.time, booked, text, kind, mark);
    }
}

#[cfg(test)]
pub(crate) mod testing;
