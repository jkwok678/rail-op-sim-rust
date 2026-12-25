//! Random logs of commands and time, to compare one engine with another.
//!
//! why: random cells on a random railway would make nearly every command a
//! refusal, so the logs are drawn over fixed railways, using their own cells
//! and the train ids their timetables create.

use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use proptest::sample::select;
use rail_core::map::RailMap;
use rail_core::timetable::{
    Action, Cell, FinishExit, FinishRemainHere, Repeat, StartNew, Stop, Timetable,
};
use serde::Serialize;

use super::operations::route_kind;
use crate::chances::{ByLevel, Chances};
use crate::clock::SPEEDS;
use crate::disruptions::DisruptionLevel;
use crate::engine::{Engine, EngineOptions};
use crate::fixtures::{cell, line, name_cells, service, signalled_loop, t, timetable};
use crate::snapshot::EngineSnapshot;
use crate::types::{CommandResult, RouteKind, SimCommand, TrainId};

/// `X`(0) `>`(1) `-`(2) `P`(3) `-`(4) `>`(5) `-`(6) `L`(7) `-`(8) `<`(9) `-`(10) `P`(11) `<`(12) `X`(13):
/// one train each way, with stations, signals and a crossing between them.
const LINE: &str = "X>-P->-L-<-P<X";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Session {
    TwoWayLine,
    /// why: the signalled loop with a timetabled train running right, and a train
    /// under signaller control standing at the far end facing it, so the train
    /// orders have a train to act on from the first second.
    SignalledLoop,
}

#[derive(Debug, Clone)]
pub(super) enum Step {
    Command(SimCommand),
    Advance(f64),
}

fn enter(time: &str, rear: i32, front: i32, signaller_control: Option<bool>) -> Action {
    Action::StartNew(StartNew {
        warning: None,
        time: t(time),
        rear: cell(rear, 0),
        front: cell(front, 0),
        signaller_control,
    })
}

fn call(location: &str, arrive: &str, depart: &str) -> Action {
    Action::Stop(Stop {
        warning: None,
        location: location.to_owned(),
        arrive: Some(t(arrive)),
        depart: Some(t(depart)),
        min_dwell_seconds: None,
    })
}

fn leave(time: &str, exit: i32) -> Action {
    Action::FinishExit(FinishExit {
        warning: None,
        time: t(time),
        exits: vec![cell(exit, 0)],
    })
}

fn two_way_line() -> (RailMap, Timetable) {
    let mut map = line(LINE);
    name_cells(&mut map, &[3], 0, "Ashfield");
    name_cells(&mut map, &[11], 0, "Barton");
    let right = vec![
        enter("06:00", 0, 1, None),
        call("Ashfield", "06:01", "06:02"),
        call("Barton", "06:04", "06:05"),
        leave("06:06", 13),
    ];
    let left = vec![
        enter("06:01", 13, 12, None),
        call("Barton", "06:02", "06:03"),
        call("Ashfield", "06:05", "06:06"),
        leave("06:07", 0),
    ];
    let mut right = service("1A01", right);
    right.repeat = Some(Repeat {
        interval_minutes: 5.0,
        headcode_increment: 2,
        count: 2,
    });
    (map, timetable(vec![right, service("2B01", left)]))
}

fn loop_with_a_train_at_each_end() -> (RailMap, Timetable) {
    let stays = Action::FinishRemainHere(FinishRemainHere { warning: None });
    let services = vec![
        service("0Z01", vec![enter("06:00", 8, 7, Some(true)), stays]),
        service("1A01", vec![enter("06:00", 0, 1, None), leave("06:05", 8)]),
    ];
    (signalled_loop(true), timetable(services))
}

/// why: at RailOS's own chances no short session would ever see a failure.
const CHANCES: Chances = Chances {
    train_failure_steps_per_hour: 100.0,
    points: ByLevel {
        minor: 4.0,
        moderate: 2.0,
        major: 1.0,
    },
    signal: ByLevel {
        minor: 6.0,
        moderate: 4.0,
        major: 3.0,
    },
    track_days: ByLevel {
        minor: 0.02,
        moderate: 0.01,
        major: 0.0,
    },
};

impl Session {
    pub fn engine(self) -> Engine {
        self.engine_from(None)
    }

    pub fn engine_from(self, snapshot: Option<EngineSnapshot>) -> Engine {
        let (map, timetable) = match self {
            Self::TwoWayLine => two_way_line(),
            Self::SignalledLoop => loop_with_a_train_at_each_end(),
        };
        let engine = Engine::new(EngineOptions {
            map: &map,
            timetable,
            snapshot,
            seed: 0,
            chances: CHANCES,
        });
        engine.unwrap()
    }

    fn cells(self) -> Vec<Cell> {
        let (width, height) = match self {
            Self::TwoWayLine => (14, 1),
            Self::SignalledLoop => (9, 2),
        };
        let row = |gy| (0..width).map(move |gx| cell(gx, gy));
        (0..height).flat_map(row).collect()
    }

    /// why: signals and exits, where a route can start or end, so a set route is not left to chance.
    fn route_ends(self) -> Vec<Cell> {
        match self {
            Self::TwoWayLine => [0, 1, 5, 9, 12, 13].map(|gx| cell(gx, 0)).to_vec(),
            Self::SignalledLoop => [(0, 0), (1, 0), (3, 0), (4, 1), (8, 0)]
                .map(|(gx, gy)| cell(gx, gy))
                .to_vec(),
        }
    }

    /// why: a click on a crossing is mostly aimed at one.
    fn crossings(self) -> Vec<Cell> {
        match self {
            Self::TwoWayLine => vec![cell(7, 0)],
            Self::SignalledLoop => self.cells(),
        }
    }

    fn train_ids(self) -> std::ops::RangeInclusive<i64> {
        match self {
            Self::TwoWayLine => 1..=4,
            Self::SignalledLoop => 1..=3,
        }
    }

    /// A route set ahead of the first train, then locked.
    ///
    /// why: random commands rarely cancel a route with a train too close to it, so these bring that about
    /// from the start. The first train comes in at cell 0 and meets its first signal at cell 1.
    pub fn lock_prelude(self) -> Vec<Step> {
        let to = match self {
            Self::TwoWayLine => 5,
            Self::SignalledLoop => 3,
        };
        vec![
            Step::Command(SimCommand::Run),
            set_route(1, to, RouteKind::Preferred),
            Step::Advance(2.0),
            Step::Command(SimCommand::CancelRoute {
                at: cell(1, 0),
                lock: true,
            }),
        ]
    }

    /// why: random commands almost never move points with failures on, so these break one set. Empty where there are none.
    fn failure_prelude(self) -> Vec<Step> {
        match self {
            Self::TwoWayLine => Vec::new(),
            Self::SignalledLoop => [
                SimCommand::SetFailureMode {
                    mode: DisruptionLevel::Major,
                },
                SimCommand::TogglePoints { at: cell(6, 0) },
                SimCommand::Acknowledge { id: 1 },
            ]
            .map(Step::Command)
            .to_vec(),
        }
    }
}

pub(super) fn set_route(from: i32, to: i32, kind: RouteKind) -> Step {
    Step::Command(SimCommand::SetRoute {
        from: cell(from, 0),
        to: cell(to, 0),
        kind,
        via: Vec::new(),
    })
}

fn train_order(train_id: TrainId) -> impl Strategy<Value = SimCommand> {
    select(vec![
        SimCommand::TakeControl { train_id },
        SimCommand::RestoreTimetable { train_id },
        SimCommand::MoveForwards { train_id },
        SimCommand::Stop { train_id },
        SimCommand::ChangeDirection { train_id },
        SimCommand::StepForward { train_id },
        SimCommand::PassRed { train_id },
        SimCommand::SignallerJoin { train_id },
        SimCommand::BecomeNewService { train_id },
        SimCommand::RepairTrain { train_id },
    ])
}

fn command(session: Session) -> impl Strategy<Value = SimCommand> {
    let at = || select(session.cells());
    let end = || prop_oneof![4 => select(session.route_ends()), 1 => at()];
    let train_id = || session.train_ids().prop_map(TrainId);
    let level = || select(&DisruptionLevel::ALL[..]);
    let speeds: Vec<f64> = SPEEDS.into_iter().chain([3.0]).collect();
    // why: a random via point almost always rules the route out, so most routes go without one.
    let via = prop_oneof![4 => Just(Vec::new()), 1 => vec(at(), 1..=2)];
    // why: weighted towards routes and train orders, the commands that move a session on; a pause or a removal mostly ends one.
    prop_oneof![
        2 => Just(SimCommand::Run),
        1 => Just(SimCommand::Pause),
        1 => select(speeds).prop_map(|speed| SimCommand::SetSpeed { speed }),
        1 => select(&[1.0, 10.0, 60.0][..]).prop_map(|minutes| SimCommand::JumpClock { minutes }),
        2 => level().prop_map(|mode| SimCommand::SetFailureMode { mode }),
        // why: a message holds the clock and refuses all else, so without these a session ends at the first.
        8 => (1..=5_i64).prop_map(|id| SimCommand::Acknowledge { id }),
        2 => (end(), route_kind()).prop_map(|(at, kind)| SimCommand::CheckRouteStart { at, kind }),
        8 => (end(), end(), route_kind(), via)
            .prop_map(|(from, to, kind, via)| SimCommand::SetRoute { from, to, kind, via }),
        2 => Just(SimCommand::SetAllAutoRoutes),
        1 => end().prop_map(|at| SimCommand::CallOn { at }),
        // why: any cell, mostly, since a cut along a route is the case that needs finding, and route ends are only its start.
        2 => (prop_oneof![3 => at(), 1 => end()], any::<bool>())
            .prop_map(|(at, lock)| SimCommand::CancelRoute { at, lock }),
        2 => at().prop_map(|at| SimCommand::TogglePoints { at }),
        2 => select(session.crossings()).prop_map(|at| SimCommand::ToggleCrossing { at }),
        4 => train_id().prop_flat_map(train_order),
        1 => train_id().prop_map(|train_id| SimCommand::RemoveTrain { train_id }),
        2 => level().prop_map(|mode| SimCommand::SetDelayMode { mode }),
        1 => (train_id(), 0..=5_i64)
            .prop_map(|(train_id, to_index)| SimCommand::SkipActions { train_id, to_index }),
        1 => (train_id(), option::of("[ -~]{0,8}"))
            .prop_map(|(train_id, reminder)| SimCommand::SetReminder { train_id, reminder }),
        1 => select(&[0.0, 1.0, 9999.0, -1.0][..])
            .prop_map(|hours| SimCommand::SetTrainFailureRate { hours }),
    ]
}

/// why: whole multiples of half a step, so a split test does not cross a float boundary on `SIM_DT - 1e-9`.
pub(super) fn half_steps() -> impl Strategy<Value = f64> + Clone {
    (0..=1800_u16).prop_map(|n| f64::from(n) * 0.05)
}

/// why: matches the host's ~16ms frame deltas times clock speed, so replay and resume also cover unaligned float carries.
fn frames() -> impl Strategy<Value = f64> {
    prop_oneof![half_steps(), 0.0..=5.0]
}

#[derive(Debug, Clone)]
pub(super) struct Log {
    pub session: Session,
    pub steps: Vec<Step>,
}

/// why: most logs start the clock, or the session never leaves prestart and the trains never appear.
fn log_of(
    session: Session,
    seconds: impl Strategy<Value = f64> + 'static,
) -> impl Strategy<Value = Log> {
    let step = prop_oneof![
        3 => command(session).prop_map(Step::Command),
        2 => seconds.prop_map(Step::Advance),
    ];
    let mostly_not = || proptest::bool::weighted(0.25);
    (
        proptest::bool::weighted(0.9),
        mostly_not(),
        mostly_not(),
        vec(step, 0..=30),
        // why: it can only be set before the clock starts, which is nearly always the first step.
        proptest::bool::weighted(1.0 / 3.0),
    )
        .prop_map(move |(start, locked, failing, drawn, trains_fail)| {
            let mut steps = Vec::new();
            if trains_fail {
                steps.push(Step::Command(SimCommand::SetTrainFailureRate {
                    hours: 1.0,
                }));
            }
            if failing {
                steps.extend(session.failure_prelude());
            }
            if locked {
                steps.extend(session.lock_prelude());
            } else if start {
                steps.push(Step::Command(SimCommand::Run));
            }
            steps.extend(drawn);
            Log { session, steps }
        })
}

fn any_session() -> impl Strategy<Value = Session> {
    select(&[Session::TwoWayLine, Session::SignalledLoop][..])
}

pub(super) fn log() -> impl Strategy<Value = Log> {
    any_session().prop_flat_map(|session| log_of(session, frames()))
}

pub(super) fn aligned_log() -> impl Strategy<Value = Log> {
    any_session().prop_flat_map(|session| log_of(session, half_steps()))
}

/// why: returns each command's result, so two runs can be compared on what the signaller was told as well as on the state.
pub(super) fn play(engine: &mut Engine, steps: &[Step]) -> Vec<CommandResult> {
    let mut results = Vec::new();
    for step in steps {
        match step {
            Step::Command(command) => results.push(engine.handle(command.clone())),
            Step::Advance(seconds) => engine.advance(*seconds),
        }
    }
    results
}

/// Fails where two values are first written differently.
///
/// why: the text tells 0 from -0, which `==` does not.
pub(super) fn same<T: Serialize>(what: &str, found: &T, expected: &T) -> Result<(), TestCaseError> {
    let found = serde_json::to_string(found).unwrap();
    let expected = serde_json::to_string(expected).unwrap();
    if found == expected {
        return Ok(());
    }
    let pairs = found.chars().zip(expected.chars());
    let from = pairs.take_while(|(a, b)| a == b).count().saturating_sub(80);
    let around = |text: &str| text.chars().skip(from).take(160).collect::<String>();
    Err(TestCaseError::fail(format!(
        "the {what} differs:\n  found    …{}\n  expected …{}",
        around(&found),
        around(&expected)
    )))
}
