//! What a timetable is made of.

// why: a service stays an ordered list of actions, the shape of a RailOS `.ttb`
// line, because a split, a reversal, or a join is not a start plus stops. The
// `.ttb` text is a codec; this object is what the editor and the validator share.

use serde::{Deserialize, Serialize};

use super::time::SimTime;
use crate::enums::string_enum;

/// why: grid cells in the app's coordinates. Element positions are these times
/// the map's `imageSize`, so nothing here stores the scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Cell {
    pub gx: i32,
    pub gy: i32,
}

/// why: the last four characters are the headcode the train carries (`1A01`);
/// any prefix disambiguates two workings that share one.
pub type ServiceRef = String;

/// why: RailOS's field is eight characters wide.
pub const MAX_SERVICE_REF_LENGTH: usize = 8;

/// why: only the service that creates the train carries a spec. A takeover
/// inherits it and keeps a headcode.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainSpec {
    pub start_speed_kmh: f64,
    pub max_speed_kmh: f64,
    pub mass_tonnes: f64,
    pub brake_force_tonnes: f64,
    pub power_kw: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signaller_speed_kmh: Option<f64>,
}

/// why: RailOS `R;mins;digits;count`. The engine expands repeats at run time so
/// editing a shuttle stays one row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repeat {
    pub interval_minutes: f64,
    /// why: added to the numeric tail of the headcode on each repeat, as RailOS does.
    pub headcode_increment: i64,
    pub count: i64,
}

/// why: the rear/front pair is how RailOS records which way the train faces,
/// and those cells must be joined track. The other kinds reuse a train that is
/// already running, so they carry no cells.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartNew {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub rear: Cell,
    pub front: Cell,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signaller_control: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartFromSplit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub from_ref: ServiceRef,
}

/// why: this service takes over the train `from_ref` finished, rather than creating one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartNewService {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub from_ref: ServiceRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartNewShuttle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub rear: Cell,
    pub front: Cell,
    /// why: the shuttle this one alternates with, not the service that fed it.
    pub other_ref: ServiceRef,
}

/// why: the first leg of a shuttle fed by a non-repeating service.
/// `from_ref` is that feeder; `other_ref` is the service this one alternates with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartShuttle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub from_ref: ServiceRef,
    pub other_ref: ServiceRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartFromShuttle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub from_ref: ServiceRef,
}

/// why: a stop with one time is RailOS `HH:MM;Location`. That time is a
/// departure at the service's first location and an arrival anywhere later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stop {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrive: Option<SimTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depart: Option<SimTime>,
    /// why: the train may not leave until it has stood this long, even after the booked departure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_dwell_seconds: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pass {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub location: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeDirection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    /// why: the service the detached portion becomes.
    pub new_ref: ServiceRef,
    /// why: how much of the train's mass goes with the detached portion, 1 to 99. Half when left out, as in RailOS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_percent: Option<f64>,
    /// why: the same for its power, 0 to 100, because either portion may have no engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinedBy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub other_ref: ServiceRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeDescription {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeMaxSpeed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub max_speed_kmh: f64,
}

/// why: `next_ref` starts where this service stopped, on the same train.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishNewService {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub next_ref: ServiceRef,
}

/// why: `other_ref` must be waiting with a `joinedBy`, or the couple has only one end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishJoin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub other_ref: ServiceRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishToShuttle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub next_ref: ServiceRef,
}

/// why: the one finish with no time of its own. A train that stays
/// put, under signaller control, is never late.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishRemainHere {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishExit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    /// why: any one of these counts, so a diverted train can still finish.
    pub exits: Vec<Cell>,
}

/// why: the train repeats back to `other_ref` until the repeat count
/// is exhausted, then terminates here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishShuttleRemainHere {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub other_ref: ServiceRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishShuttleNewService {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<bool>,
    pub time: SimTime,
    pub next_ref: ServiceRef,
    /// why: the shuttle this one was alternating with, distinct from the ordinary service `next_ref` it hands to.
    pub other_ref: ServiceRef,
}

/// why: `warning` is RailOS `[W]`, which announces the action to the signaller; it
/// does not stop the train. Only `finishRemainHere` and `finishExit` end the
/// train's day. The other finishes hand it to another service, so it keeps running.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    StartNew(StartNew),
    StartFromSplit(StartFromSplit),
    StartNewService(StartNewService),
    StartNewShuttle(StartNewShuttle),
    StartShuttle(StartShuttle),
    StartFromShuttle(StartFromShuttle),
    Stop(Stop),
    Pass(Pass),
    ChangeDirection(ChangeDirection),
    FrontSplit(Split),
    RearSplit(Split),
    JoinedBy(JoinedBy),
    ChangeDescription(ChangeDescription),
    ChangeMaxSpeed(ChangeMaxSpeed),
    FinishNewService(FinishNewService),
    FinishJoin(FinishJoin),
    FinishToShuttle(FinishToShuttle),
    FinishRemainHere(FinishRemainHere),
    FinishExit(FinishExit),
    FinishShuttleRemainHere(FinishShuttleRemainHere),
    FinishShuttleNewService(FinishShuttleNewService),
}

string_enum! {
    ActionKind {
        StartNew => "startNew",
        StartFromSplit => "startFromSplit",
        StartNewService => "startNewService",
        StartNewShuttle => "startNewShuttle",
        StartShuttle => "startShuttle",
        StartFromShuttle => "startFromShuttle",
        Stop => "stop",
        Pass => "pass",
        ChangeDirection => "changeDirection",
        FrontSplit => "frontSplit",
        RearSplit => "rearSplit",
        JoinedBy => "joinedBy",
        ChangeDescription => "changeDescription",
        ChangeMaxSpeed => "changeMaxSpeed",
        FinishNewService => "finishNewService",
        FinishJoin => "finishJoin",
        FinishToShuttle => "finishToShuttle",
        FinishRemainHere => "finishRemainHere",
        FinishExit => "finishExit",
        FinishShuttleRemainHere => "finishShuttleRemainHere",
        FinishShuttleNewService => "finishShuttleNewService",
    }
}

/// Runs the same code on the struct inside any action.
macro_rules! with_action {
    ($action:expr, $inner:ident => $body:expr) => {
        match $action {
            Action::StartNew($inner) => $body,
            Action::StartFromSplit($inner) => $body,
            Action::StartNewService($inner) => $body,
            Action::StartNewShuttle($inner) => $body,
            Action::StartShuttle($inner) => $body,
            Action::StartFromShuttle($inner) => $body,
            Action::Stop($inner) => $body,
            Action::Pass($inner) => $body,
            Action::ChangeDirection($inner) => $body,
            Action::FrontSplit($inner) => $body,
            Action::RearSplit($inner) => $body,
            Action::JoinedBy($inner) => $body,
            Action::ChangeDescription($inner) => $body,
            Action::ChangeMaxSpeed($inner) => $body,
            Action::FinishNewService($inner) => $body,
            Action::FinishJoin($inner) => $body,
            Action::FinishToShuttle($inner) => $body,
            Action::FinishRemainHere($inner) => $body,
            Action::FinishExit($inner) => $body,
            Action::FinishShuttleRemainHere($inner) => $body,
            Action::FinishShuttleNewService($inner) => $body,
        }
    };
}

impl Action {
    pub const fn kind(&self) -> ActionKind {
        match self {
            Self::StartNew(_) => ActionKind::StartNew,
            Self::StartFromSplit(_) => ActionKind::StartFromSplit,
            Self::StartNewService(_) => ActionKind::StartNewService,
            Self::StartNewShuttle(_) => ActionKind::StartNewShuttle,
            Self::StartShuttle(_) => ActionKind::StartShuttle,
            Self::StartFromShuttle(_) => ActionKind::StartFromShuttle,
            Self::Stop(_) => ActionKind::Stop,
            Self::Pass(_) => ActionKind::Pass,
            Self::ChangeDirection(_) => ActionKind::ChangeDirection,
            Self::FrontSplit(_) => ActionKind::FrontSplit,
            Self::RearSplit(_) => ActionKind::RearSplit,
            Self::JoinedBy(_) => ActionKind::JoinedBy,
            Self::ChangeDescription(_) => ActionKind::ChangeDescription,
            Self::ChangeMaxSpeed(_) => ActionKind::ChangeMaxSpeed,
            Self::FinishNewService(_) => ActionKind::FinishNewService,
            Self::FinishJoin(_) => ActionKind::FinishJoin,
            Self::FinishToShuttle(_) => ActionKind::FinishToShuttle,
            Self::FinishRemainHere(_) => ActionKind::FinishRemainHere,
            Self::FinishExit(_) => ActionKind::FinishExit,
            Self::FinishShuttleRemainHere(_) => ActionKind::FinishShuttleRemainHere,
            Self::FinishShuttleNewService(_) => ActionKind::FinishShuttleNewService,
        }
    }

    /// Whether the action is announced to the signaller.
    pub fn warning(&self) -> bool {
        with_action!(self, a => a.warning) == Some(true)
    }

    pub fn set_warning(&mut self, warning: Option<bool>) {
        with_action!(self, a => a.warning = warning);
    }

    pub(super) fn clear_warning(&mut self) {
        with_action!(self, a => a.warning = None);
    }

    /// The `time` field, which every kind but a stop and `finishRemainHere` has.
    pub(super) const fn time_mut(&mut self) -> Option<&mut SimTime> {
        match self {
            Self::Stop(_) | Self::FinishRemainHere(_) => None,
            Self::StartNew(a) => Some(&mut a.time),
            Self::StartFromSplit(a) => Some(&mut a.time),
            Self::StartNewService(a) => Some(&mut a.time),
            Self::StartNewShuttle(a) => Some(&mut a.time),
            Self::StartShuttle(a) => Some(&mut a.time),
            Self::StartFromShuttle(a) => Some(&mut a.time),
            Self::Pass(a) => Some(&mut a.time),
            Self::ChangeDirection(a) => Some(&mut a.time),
            Self::FrontSplit(a) => Some(&mut a.time),
            Self::RearSplit(a) => Some(&mut a.time),
            Self::JoinedBy(a) => Some(&mut a.time),
            Self::ChangeDescription(a) => Some(&mut a.time),
            Self::ChangeMaxSpeed(a) => Some(&mut a.time),
            Self::FinishNewService(a) => Some(&mut a.time),
            Self::FinishJoin(a) => Some(&mut a.time),
            Self::FinishToShuttle(a) => Some(&mut a.time),
            Self::FinishExit(a) => Some(&mut a.time),
            Self::FinishShuttleRemainHere(a) => Some(&mut a.time),
            Self::FinishShuttleNewService(a) => Some(&mut a.time),
        }
    }
}

pub const START_KINDS: &[ActionKind] = &[
    ActionKind::StartNew,
    ActionKind::StartFromSplit,
    ActionKind::StartNewService,
    ActionKind::StartNewShuttle,
    ActionKind::StartShuttle,
    ActionKind::StartFromShuttle,
];

pub const FINISH_KINDS: &[ActionKind] = &[
    ActionKind::FinishNewService,
    ActionKind::FinishJoin,
    ActionKind::FinishToShuttle,
    ActionKind::FinishRemainHere,
    ActionKind::FinishExit,
    ActionKind::FinishShuttleRemainHere,
    ActionKind::FinishShuttleNewService,
];

pub const INTERMEDIATE_KINDS: &[ActionKind] = &[
    ActionKind::Stop,
    ActionKind::Pass,
    ActionKind::ChangeDirection,
    ActionKind::FrontSplit,
    ActionKind::RearSplit,
    ActionKind::JoinedBy,
    ActionKind::ChangeDescription,
    ActionKind::ChangeMaxSpeed,
];

pub const SHUTTLE_KINDS: &[ActionKind] = &[
    ActionKind::StartNewShuttle,
    ActionKind::StartShuttle,
    ActionKind::StartFromShuttle,
    ActionKind::FinishToShuttle,
    ActionKind::FinishShuttleRemainHere,
    ActionKind::FinishShuttleNewService,
];

/// why: these starts put a new train on the map, so the service must carry a `TrainSpec`.
pub const TRAIN_CREATING_KINDS: &[ActionKind] =
    &[ActionKind::StartNew, ActionKind::StartNewShuttle];

pub fn is_start_action(action: &Action) -> bool {
    START_KINDS.contains(&action.kind())
}

pub fn is_finish_action(action: &Action) -> bool {
    FINISH_KINDS.contains(&action.kind())
}

pub fn is_intermediate_action(action: &Action) -> bool {
    INTERMEDIATE_KINDS.contains(&action.kind())
}

pub fn is_shuttle_action(action: &Action) -> bool {
    SHUTTLE_KINDS.contains(&action.kind())
}

pub fn creates_train(action: &Action) -> bool {
    TRAIN_CREATING_KINDS.contains(&action.kind())
}

/// why: nothing for `finishRemainHere`, the one action with no booked time. A
/// train that stays put is never late.
pub fn action_time(action: &Action) -> Option<SimTime> {
    match action {
        Action::Stop(stop) => stop.arrive.or(stop.depart),
        Action::FinishRemainHere(_) => None,
        Action::StartNew(a) => Some(a.time),
        Action::StartFromSplit(a) => Some(a.time),
        Action::StartNewService(a) => Some(a.time),
        Action::StartNewShuttle(a) => Some(a.time),
        Action::StartShuttle(a) => Some(a.time),
        Action::StartFromShuttle(a) => Some(a.time),
        Action::Pass(a) => Some(a.time),
        Action::ChangeDirection(a) => Some(a.time),
        Action::FrontSplit(a) => Some(a.time),
        Action::RearSplit(a) => Some(a.time),
        Action::JoinedBy(a) => Some(a.time),
        Action::ChangeDescription(a) => Some(a.time),
        Action::ChangeMaxSpeed(a) => Some(a.time),
        Action::FinishNewService(a) => Some(a.time),
        Action::FinishJoin(a) => Some(a.time),
        Action::FinishToShuttle(a) => Some(a.time),
        Action::FinishExit(a) => Some(a.time),
        Action::FinishShuttleRemainHere(a) => Some(a.time),
        Action::FinishShuttleNewService(a) => Some(a.time),
    }
}

/// why: a stop holds the train until its departure, so what follows is timed from there.
pub fn action_end_time(action: &Action) -> Option<SimTime> {
    match action {
        Action::Stop(stop) => stop.depart.or(stop.arrive),
        _ => action_time(action),
    }
}

pub fn action_location(action: &Action) -> Option<&str> {
    match action {
        Action::Stop(stop) => Some(&stop.location),
        Action::Pass(pass) => Some(&pass.location),
        _ => None,
    }
}

/// why: `actions` is a flat list, not `{ start, intermediates, finish }`, so the
/// editor can reorder and the validator can report a missing start. A shape
/// that makes the mistake unrepresentable also makes it unreportable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Service {
    #[serde(rename = "ref")]
    pub reference: ServiceRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// why: required exactly when the first action creates the train.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub train: Option<TrainSpec>,
    pub actions: Vec<Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimetableComment {
    /// why: without RailOS's leading star.
    pub text: String,
    /// why: how many services come before it. A comment belongs to its place in the list, so deleting the first service under a heading keeps the heading.
    pub above: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timetable {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// why: no service may start before this. It is RailOS's first `.ttb` line.
    pub start_time: SimTime,
    pub services: Vec<Service>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<TimetableComment>,
}
