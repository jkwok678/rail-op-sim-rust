//! The state of a session, and the commands that change it.

use std::ops::{Index, IndexMut};

use rail_core::timetable::{Cell, ServiceRef, SimTime};
use serde::{Deserialize, Serialize};

use crate::disruptions::DisruptionLevel;
use crate::graph::{NodeId, PerNode, RailIndex, Seg};

/// why: the four 32-bit words of an `sfc32` generator, kept in the state so a saved session carries on with the same numbers.
pub type RandomState = [u32; 4];

/// why: RailOS `Level2OperMode`: set up, running, or stopped part way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunState {
    Prestart,
    Running,
    Paused,
}

/// why: `Auto` stays set after a train passes and the signals step back up
/// behind it; `Preferred` and `Unrestricted` release as the train passes.
/// `Unrestricted` may use any connected track, not only preferred direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteKind {
    Auto,
    Preferred,
    Unrestricted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub id: String,
    pub kind: RouteKind,
    pub segs: Vec<Seg>,
}

/// why: found, but not committed until `commit_at`, so the setting delay elapses first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRoute {
    pub route: Route,
    pub commit_at: SimTime,
    pub lies: Vec<(NodeId, RailIndex)>,
}

/// why: the latest train to leave at an exit by an automatic route. It still
/// holds signals back until it has run clear of the ones beyond the railway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Departure {
    pub exit: NodeId,
    /// why: when the last signal before the exit clears to yellow, double yellow and green.
    pub clears_at: [SimTime; 3],
}

/// why: a route cancelled in front of a moving train. It no longer sets any signal,
/// but its track stays held until `release_at`, as RailOS approach locking does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockedRoute {
    pub route: Route,
    pub release_at: SimTime,
    /// why: the id of the route it was cut from. RailOS will not cancel the rest of that one until the lock ends.
    #[serde(deserialize_with = "Option::deserialize")]
    pub part_of: Option<String>,
}

/// why: after RailOS, `Up` lets the road over and closes the railway, and
/// `Down` does the opposite. While `Lowering` or `Raising`, the railway stays closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BarrierState {
    Up,
    Lowering,
    Down,
    Raising,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossingState {
    pub barriers: BarrierState,
    /// why: when `Lowering` or `Raising` finishes and the barriers may change what they protect.
    pub change_at: SimTime,
    pub down_since: SimTime,
    /// why: a train has been over the crossing since the barriers went down, which changes the excess-down count.
    pub train_seen: bool,
    /// why: lowered by a click, so it rises only by a click, as in RailOS.
    pub manual: bool,
    /// why: the idle-crossing warning has been logged for this spell, so it is not logged again on every step.
    pub warned: bool,
}

/// What a standing train waits for. A train that waits for nothing has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitReason {
    Signal,
    Train,
    Buffers,
    Station,
    Signaller,
    Power,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrainStatus {
    Running,
    Dwelling,
    Waiting,
    Spad,
    Crashed,
    Derailed,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SignallerOrder {
    Stop,
    Move,
    Step {
        #[serde(rename = "remainingM")]
        remaining_m: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TrainControl {
    Timetable,
    Signaller {
        order: SignallerOrder,
        /// why: the named location where control was taken while stopped, so
        /// restoring the timetable can resume there. `None` when taken en route
        /// or the train was created under signaller control.
        #[serde(deserialize_with = "Option::deserialize")]
        restore_location: Option<String>,
        /// why: the facing signal this train may pass at danger, once.
        #[serde(deserialize_with = "Option::deserialize")]
        allowed_red_signal_node: Option<NodeId>,
    },
}

/// why: the action of one service, by its place in that service's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionReminder {
    #[serde(rename = "ref")]
    pub service: ServiceRef,
    pub index: usize,
    /// why: RailOS lists the arrival and the departure of one stop apart, so either can be chosen.
    pub departure: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainWorking {
    #[serde(rename = "ref")]
    pub service: ServiceRef,
    pub repeat: i64,
    /// why: the next action, not the one in progress.
    pub index: usize,
    #[serde(deserialize_with = "Option::deserialize")]
    pub at: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub arrived_at: Option<SimTime>,
    pub last_action_at: SimTime,
    /// why: `None` until the dwell has been worked out; the train must not leave `at` before it.
    #[serde(deserialize_with = "Option::deserialize")]
    pub release_at: Option<SimTime>,
    /// why: seconds added on top of a stop's minimum dwell. A front split adds
    /// enough for the rear portion to let the front leave first.
    pub extra_dwell: f64,
    /// why: a hold for this action is logged once.
    pub held_reported: bool,
    pub done: bool,
}

/// why: never used again in a session, so a stale one names a train that has gone and not another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrainId(pub i64);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Train {
    pub id: TrainId,
    pub headcode: String,
    pub description: String,
    pub mass_kg: f64,
    /// why: the engine's own output, as the timetable gives it. Less than this reaches the rail.
    pub power_w: f64,
    /// why: no power until repaired, but it keeps its place in the timetable.
    pub failed: bool,
    /// why: RailOS says a failed train cannot join another once, and not again until it is repaired.
    pub join_refused: bool,
    /// why: full-service deceleration, in m/s².
    pub brake_rate: f64,
    pub max_speed: f64,
    /// why: metres per second under signaller control, or `None` when the train is uncapped.
    #[serde(deserialize_with = "Option::deserialize")]
    pub signaller_max_speed: Option<f64>,
    pub length_m: f64,
    /// why: occupied segments, rear first. The front is the last one.
    pub segs: Vec<Seg>,
    /// why: metres the front has run into the last segment, so the rear can be placed `TRAIN_CELLS` behind it.
    pub front_m: f64,
    /// why: metres per second. The view converts this to km/h.
    pub speed: f64,
    pub status: TrainStatus,
    #[serde(deserialize_with = "Option::deserialize")]
    pub wait: Option<WaitReason>,
    pub control: TrainControl,
    #[serde(deserialize_with = "Option::deserialize")]
    pub reminder: Option<String>,
    /// why: RailOS `Reminder` on an action. Each is dropped when it fires, so it is not raised again on a repeat.
    pub action_reminders: Vec<ActionReminder>,
    /// why: the train may be called on past the protecting red signal.
    pub calling_on_allowed: bool,
    /// why: advancing under calling-on authority, which caps speed.
    pub calling_on: bool,
    /// why: the red signal this train was called on past. Cleared once the train has entered past it.
    #[serde(deserialize_with = "Option::deserialize")]
    pub allowed_call_on_node: Option<NodeId>,
    /// why: seconds of random delay the train still has. It goes with it to later stops, and into its next service.
    #[serde(rename = "delayS")]
    pub delay_s: f64,
    pub working: TrainWorking,
}

/// The trains on the railway, in the order they came.
///
/// why: rules pass a `TrainId` and look the train up, as one train is changed
/// while the others are read. A train that leaves or is joined to another part
/// way through a step can still be named by the rest of that step, so it is kept
/// aside until `forget_gone`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Trains {
    live: Vec<Train>,
    #[serde(skip)]
    gone: Vec<Train>,
    #[serde(skip)]
    added: Added,
}

/// The trains put on while someone is going through the list.
#[derive(Debug, Clone, PartialEq, Default)]
struct Added {
    watched: bool,
    trains: Vec<TrainId>,
}

impl Trains {
    pub fn iter(&self) -> std::slice::Iter<'_, Train> {
        self.live.iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Train> {
        self.live.iter_mut()
    }

    /// The ids of the trains there now, so they can be changed one by one.
    pub fn ids(&self) -> Vec<TrainId> {
        self.live.iter().map(|train| train.id).collect()
    }

    pub fn len(&self) -> usize {
        self.live.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// A train on the railway. One that has gone is not found.
    pub fn find(&self, id: TrainId) -> Option<&Train> {
        self.live.iter().find(|train| train.id == id)
    }

    pub fn find_mut(&mut self, id: TrainId) -> Option<&mut Train> {
        self.live.iter_mut().find(|train| train.id == id)
    }

    pub fn push(&mut self, train: Train) {
        if self.added.watched {
            self.added.trains.push(train.id);
        }
        self.live.push(train);
    }

    /// Takes a train off the railway. It can be indexed until `forget_gone`.
    pub fn remove(&mut self, id: TrainId) {
        self.added.watched = false;
        if let Some(at) = self.live.iter().position(|train| train.id == id) {
            self.gone.push(self.live.remove(at));
        }
    }

    /// Call at the end of every step and command.
    pub fn forget_gone(&mut self) {
        self.gone.clear();
        self.added = Added::default();
    }

    /// Keeps note of trains put on from here until one is taken off.
    ///
    /// why: TypeScript goes through its list while trains are added to it. Taking
    /// one off makes a new list, so what is added after that is not come to.
    pub fn watch_added(&mut self) {
        self.added = Added {
            watched: true,
            trains: Vec::new(),
        };
    }

    /// The trains put on since `watch_added` or the last call.
    pub fn take_added(&mut self) -> Vec<TrainId> {
        std::mem::take(&mut self.added.trains)
    }
}

impl Index<TrainId> for Trains {
    type Output = Train;

    /// why: an id is only passed on by a rule that has just found its train, so a missing one is a programming error.
    fn index(&self, id: TrainId) -> &Train {
        match self.live.iter().chain(&self.gone).find(|t| t.id == id) {
            Some(train) => train,
            None => unreachable!("train {} is not in this session", id.0),
        }
    }
}

impl IndexMut<TrainId> for Trains {
    fn index_mut(&mut self, id: TrainId) -> &mut Train {
        let mut all = self.live.iter_mut().chain(&mut self.gone);
        match all.find(|t| t.id == id) {
            Some(train) => train,
            None => unreachable!("train {} is not in this session", id.0),
        }
    }
}

impl<'a> IntoIterator for &'a Trains {
    type Item = &'a Train;
    type IntoIter = std::slice::Iter<'a, Train>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl FromIterator<Train> for Trains {
    fn from_iter<I: IntoIterator<Item = Train>>(trains: I) -> Self {
        Self {
            live: trains.into_iter().collect(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    pub time: SimTime,
    pub level: LogLevel,
    pub text: String,
    /// why: set only on a line RailOS also shows over the map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
}

/// why: a message box in RailOS. The clock waits until the player closes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimMessage {
    pub id: i64,
    pub text: String,
}

/// why: what failed follows from the node, so it is not said here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub node: NodeId,
    pub failed_at: SimTime,
    pub repair_at: SimTime,
}

/// why: RailOS performance counters. Minutes are whole minutes, matching the operate display.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counters {
    pub on_time_arrivals: f64,
    pub late_arrivals: f64,
    pub early_arrivals: f64,
    pub tot_late_arr_mins: f64,
    pub tot_early_arr_mins: f64,
    pub on_time_passes: f64,
    pub late_passes: f64,
    pub early_passes: f64,
    pub tot_late_pass_mins: f64,
    pub tot_early_pass_mins: f64,
    pub on_time_deps: f64,
    pub late_deps: f64,
    pub tot_late_dep_mins: f64,
    pub on_time_exits: f64,
    pub late_exits: f64,
    pub early_exits: f64,
    pub tot_late_exit_mins: f64,
    pub tot_early_exit_mins: f64,
    pub missed_stops: f64,
    pub other_missed_events: f64,
    /// why: RailOS `SkippedTTEvents`, the significant events a train was moved past by a skip or an early follow-on.
    pub skipped_events: f64,
    pub unexpected_exits: f64,
    pub incorrect_exits: f64,
    pub spads: f64,
    /// why: routes locked in front of a moving train. Each put a signal back to red that the train may not stop at.
    pub spad_risks: f64,
    pub derailments: f64,
    pub crashed_trains: f64,
    /// why: minutes the barriers were down beyond the traffic. All of a down
    /// spell with no train over the crossing counts, otherwise only the time
    /// past the allowance.
    pub excess_lc_down_mins: f64,
    /// why: the random delay each train had as it departed. The score takes it off the lateness, as it is not the player's fault.
    pub random_delay_mins: f64,
    pub train_failures: f64,
}

/// why: arrivals booked before now that a running train, or a service not yet started, has not reached.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unreached {
    pub count: f64,
    /// why: seconds, summed, so the minutes late at any clock time are `(count * time - booked_sum) / 60`.
    pub booked_sum: f64,
}

/// why: what the score needs that moves with the clock. Late locations and
/// barriers still down are kept as the times they were booked or went down, so
/// this changes when one is reached or becomes due, and not every second.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoringBasis {
    pub unreached: Unreached,
    /// why: when each crossing now down went down, as the summary charges a spell still going.
    pub crossings_down_since: Vec<SimTime>,
    pub max_lateness: MaxLateness,
}

/// why: RailOS reads this off the log. `line` is the whole log line, and `None` while there is none.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MaxLateness {
    pub mins: f64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub line: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Pending,
    Running,
    Done,
}

/// why: one repeat of a service that creates its own train. A takeover has no run of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceRun {
    #[serde(rename = "ref")]
    pub service: ServiceRef,
    pub repeat: i64,
    pub status: RunStatus,
    /// why: a blocked entry is logged once.
    pub blocked_reported: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    pub train_id: Option<TrainId>,
}

/// why: one repeat of a service, the unit RailOS keeps a `RunningEntry` for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkingRef {
    #[serde(rename = "ref")]
    pub service: ServiceRef,
    pub repeat: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimState {
    /// why: seconds since 00:00 on day one, the same clock as a timetable `SimTime`.
    pub time: SimTime,
    /// why: timetable seconds advanced but not yet stepped, as `advance` only
    /// steps in whole `SIM_DT`s. Saved, so a resumed session steps on the same ticks.
    pub carry: f64,
    pub run: RunState,
    pub speed: f64,
    /// why: the rail each switch lies on, because a route locks points before the train arrives.
    pub lies: PerNode<RailIndex>,
    /// why: 0 red, 1 yellow, 2 double yellow, 3 green. A higher value is less restrictive.
    pub aspects: PerNode<i32>,
    /// why: signals currently showing calling-on, which is authority past a red and not a fourth aspect.
    pub calling_on_signals: Vec<NodeId>,
    /// why: parallel to the graph's crossings, so a crossing is addressed by that index.
    pub crossings: Vec<CrossingState>,
    pub routes: Vec<Route>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub pending: Option<PendingRoute>,
    /// why: kept apart from `routes`, so no signal can ever clear along locked track.
    pub locked_routes: Vec<LockedRoute>,
    /// why: at most one per exit. One whose times have all passed changes nothing.
    pub departures: Vec<Departure>,
    pub next_route_id: i64,
    pub trains: Trains,
    pub next_train_id: i64,
    pub runs: Vec<ServiceRun>,
    /// why: the repeats a train took over rather than created, as RailOS sets
    /// `RunningEntry` for those too. The score counts the others as not started.
    #[serde(deserialize_with = "Option::deserialize")]
    pub taken_over: Option<Vec<WorkingRef>>,
    pub counters: Counters,
    /// why: in the state, so a replay or a resumed session draws the same numbers.
    pub random: RandomState,
    /// why: oldest first. While there is one, the engine takes no steps.
    pub messages: Vec<SimMessage>,
    pub next_message_id: i64,
    pub delay_mode: DisruptionLevel,
    /// why: a delay to any train rules out another for five minutes.
    #[serde(deserialize_with = "Option::deserialize")]
    pub last_delay_at: Option<SimTime>,
    /// why: the mean hours between failures of one train, or 0 for never.
    pub train_failure_hours: f64,
    /// why: how often points, signals and track fail. Trains have a setting of their own.
    pub failure_mode: DisruptionLevel,
    pub failures: Vec<Failure>,
    /// why: a restriction is rolled for once a minute, so a save must say when it last was.
    pub track_checked_at: SimTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SimCommand {
    Run,
    Pause,
    SetSpeed {
        speed: f64,
    },
    JumpClock {
        minutes: f64,
    },
    Acknowledge {
        id: i64,
    },
    SetDelayMode {
        mode: DisruptionLevel,
    },
    SetFailureMode {
        mode: DisruptionLevel,
    },
    CheckRouteStart {
        at: Cell,
        kind: RouteKind,
    },
    SetRoute {
        from: Cell,
        to: Cell,
        kind: RouteKind,
        /// why: tracks the signaller pinned, in order, so the search goes the way they mean.
        via: Vec<Cell>,
    },
    SetAllAutoRoutes,
    CallOn {
        at: Cell,
    },
    CancelRoute {
        at: Cell,
        /// why: when a moving train is on the route or coming towards it, hold the track for two minutes instead of refusing.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        lock: bool,
    },
    TogglePoints {
        at: Cell,
    },
    ToggleCrossing {
        at: Cell,
    },
    TakeControl {
        train_id: TrainId,
    },
    RestoreTimetable {
        train_id: TrainId,
    },
    MoveForwards {
        train_id: TrainId,
    },
    Stop {
        train_id: TrainId,
    },
    ChangeDirection {
        train_id: TrainId,
    },
    StepForward {
        train_id: TrainId,
    },
    PassRed {
        train_id: TrainId,
    },
    RemoveTrain {
        train_id: TrainId,
    },
    SignallerJoin {
        train_id: TrainId,
    },
    SkipActions {
        train_id: TrainId,
        to_index: i64,
    },
    BecomeNewService {
        train_id: TrainId,
    },
    SetReminder {
        train_id: TrainId,
        reminder: Option<String>,
    },
    SetActionReminder {
        train_id: TrainId,
        index: i64,
        /// why: for a stop with two different times, remind at the departure and not the arrival.
        departure: bool,
    },
    SetTrainFailureRate {
        hours: f64,
    },
    RepairTrain {
        train_id: TrainId,
    },
}

/// why: formatted once. A working's booked rows do not change as the clock advances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainTimetableRow {
    #[serde(deserialize_with = "Option::deserialize")]
    pub time: Option<String>,
    pub label: String,
    /// why: RailOS lists a stop with two different times as two rows, and a reminder can go on either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Box<TrainTimetableSplit>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainTimetableSplit {
    pub arrival: TrainTimetableRow,
    pub departure: TrainTimetableRow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrainTimetableState {
    Done,
    Next,
    Upcoming,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainTimetableEntry {
    #[serde(flatten)]
    pub row: TrainTimetableRow,
    pub state: TrainTimetableState,
}

/// why: a refusal always carries a message; a success only does when there is something to say.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// why: set on the one refusal that sending the same cancel again with `lock: true` would turn into a lock, so a client need not read the message to know.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_lock: bool,
    /// why: set when a message box and the warnings already say the same, so a client need not say it again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub announced: bool,
}

impl CommandResult {
    pub fn done() -> Self {
        Self {
            ok: true,
            ..Self::default()
        }
    }

    pub fn done_saying(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: Some(message.into()),
            ..Self::default()
        }
    }

    pub fn refused(message: impl Into<String>) -> Self {
        Self {
            message: Some(message.into()),
            ..Self::default()
        }
    }
}
