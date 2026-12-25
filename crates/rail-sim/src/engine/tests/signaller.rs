//! What a signaller does and sees, shared by the interlocking tests.

use rail_core::timetable::{
    Action, Cell, FinishExit, FinishRemainHere, SimTime, StartNew, Stop, Timetable,
};

use crate::fixtures::{Session, cell, service, session, timetable};
use crate::graph::Seg;
use crate::types::{BarrierState, CommandResult, Route, RouteKind, SimCommand, TrainId};

pub(super) fn done() -> CommandResult {
    CommandResult::done()
}

pub(super) fn refused(message: &str) -> CommandResult {
    CommandResult::refused(message)
}

/// A new session on a railway, with the clock running.
pub(super) fn running(map: &rail_core::map::RailMap) -> Session {
    let mut s = session(map);
    run(&mut s);
    s
}

pub(super) fn run(s: &mut Session) {
    s.handle(SimCommand::Run);
}

pub(super) fn try_route(s: &mut Session, from: Cell, to: Cell, kind: RouteKind) -> CommandResult {
    let via = Vec::new();
    s.handle(SimCommand::SetRoute {
        from,
        to,
        kind,
        via,
    })
}

/// Sets a route along the bottom row, which must work.
pub(super) fn set(s: &mut Session, from: i32, to: i32, kind: RouteKind) {
    let result = try_route(s, cell(from, 0), cell(to, 0), kind);
    assert_eq!(result, done(), "{kind:?} from {from} to {to}");
}

pub(super) fn cancel(s: &mut Session, at: Cell) -> CommandResult {
    s.handle(SimCommand::CancelRoute { at, lock: false })
}

pub(super) fn lock(s: &mut Session, at: Cell) -> CommandResult {
    s.handle(SimCommand::CancelRoute { at, lock: true })
}

pub(super) fn throw(s: &mut Session, at: Cell) -> CommandResult {
    s.handle(SimCommand::TogglePoints { at })
}

/// Takes a train off the railway, as if it had never come.
pub(super) fn take_away(s: &mut Session, train: TrainId) {
    s.state_mut().trains.remove(train);
}

/// Stops a train where it is.
pub(super) fn halt(s: &mut Session, train_id: TrainId) {
    s.handle(SimCommand::TakeControl { train_id });
    s.handle(SimCommand::Stop { train_id });
    while s.train(train_id).speed > 0.0 {
        s.advance(0.1);
    }
}

/// The aspect of a signal in the bottom row.
pub(super) fn aspect(s: &Session, gx: i32) -> i32 {
    let signals = s.view().signals;
    let signal = signals.iter().find(|s| (s.gx, s.gy) == (gx, 0));
    signal.unwrap().aspect
}

pub(super) fn barriers(s: &Session) -> Vec<BarrierState> {
    let crossings = s.view().level_crossings;
    crossings.iter().map(|lc| lc.barriers).collect()
}

pub(super) fn cells(s: &Session, segs: &[Seg]) -> Vec<Cell> {
    segs.iter().map(|seg| s.graph()[seg.node].cell).collect()
}

pub(super) fn gxs(s: &Session, segs: &[Seg]) -> Vec<i32> {
    cells(s, segs).iter().map(|cell| cell.gx).collect()
}

pub(super) fn route_gxs(s: &Session) -> Vec<Vec<i32>> {
    let routes = s.state().routes.iter();
    routes.map(|route| gxs(s, &route.segs)).collect()
}

pub(super) fn locked_gxs(s: &Session) -> Vec<Vec<i32>> {
    let locks = s.state().locked_routes.iter();
    locks.map(|lock| gxs(s, &lock.route.segs)).collect()
}

/// The cell each route starts at.
pub(super) fn route_starts(s: &Session) -> Vec<Cell> {
    let first = |route: &Route| s.graph()[route.segs[0].node].cell;
    s.state().routes.iter().map(first).collect()
}

/// The text of the log lines since the last look.
pub(super) fn texts(s: &mut Session) -> Vec<String> {
    s.drain_log().into_iter().map(|line| line.text).collect()
}

pub(super) fn start_new(time: SimTime, rear: Cell, front: Cell) -> Action {
    Action::StartNew(StartNew {
        warning: None,
        time,
        rear,
        front,
        signaller_control: None,
    })
}

pub(super) fn finish_exit(time: SimTime, exit: Cell) -> Action {
    Action::FinishExit(FinishExit {
        warning: None,
        time,
        exits: vec![exit],
    })
}

/// Two trains for one platform, both at 06:00: 1A01 starts in `bay`, and 2B02 comes to it from `outside`.
pub(super) fn two_for_the_bay(bay: (Cell, Cell), outside: (Cell, Cell)) -> Timetable {
    let start = 21_600.0;
    let calls = |(rear, front), arrive| {
        vec![
            start_new(start, rear, front),
            Action::Stop(Stop {
                warning: None,
                location: "Bay".to_owned(),
                arrive: Some(arrive),
                depart: None,
                min_dwell_seconds: None,
            }),
            Action::FinishRemainHere(FinishRemainHere { warning: None }),
        ]
    };
    timetable(vec![
        service("1A01", calls(bay, start)),
        service("2B02", calls(outside, start + 300.0)),
    ])
}
