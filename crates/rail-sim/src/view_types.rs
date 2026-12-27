//! What the page shows: small, plain data worked out from the state.

use rail_core::enums::{SignalType, StraightType, SwitchType};
use rail_core::timetable::{Cell, ServiceRef, SimTime};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::disruptions::{DisruptionLevel, FailureKind, RepairBand};
use crate::types::{
    BarrierState, Counters, RouteKind, RunState, ScoringBasis, SignallerOrder, SimMessage, TrainId,
    TrainStatus, TrainTimetableRow, WaitReason,
};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewSeg {
    pub gx: i32,
    pub gy: i32,
    pub entry: u8,
    pub exit: u8,
    /// why: fraction of the way from `entry` to `exit`, so the renderer can clip a partially occupied cell.
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SignallerMode {
    Stop,
    Move,
    Step,
}

impl From<SignallerOrder> for SignallerMode {
    fn from(order: SignallerOrder) -> Self {
        match order {
            SignallerOrder::Stop => Self::Stop,
            SignallerOrder::Move => Self::Move,
            SignallerOrder::Step { .. } => Self::Step,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainView {
    pub id: TrainId,
    pub headcode: String,
    /// why: left out when the headcode already says it all, so most trains send nothing extra.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_service_ref: Option<String>,
    pub description: String,
    pub status: TrainStatus,
    #[serde(deserialize_with = "Option::deserialize")]
    pub wait: Option<WaitReason>,
    pub speed_kmh: f64,
    /// why: rear first. The front is the `to` end of the last segment.
    pub segs: Vec<ViewSeg>,
    pub next: String,
    /// why: rows for this index are drained apart from the view.
    pub timetable_index: usize,
    /// why: the train is at the stop its next action names, so only the departure is still to come.
    pub arrived: bool,
    /// why: together with `status`, decides whether a step is done, next, or still to come.
    pub working_done: bool,
    pub signaller_control: bool,
    pub signaller_mode: SignallerMode,
    pub can_restore_timetable: bool,
    /// why: the follow-on the train can become early, while it is still here. `None` when it cannot.
    #[serde(deserialize_with = "Option::deserialize")]
    pub follow_on_service_ref: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub reminder: Option<String>,
    pub calling_on_allowed: bool,
    /// why: whole minutes, and left out under one, as most trains have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_delay_mins: Option<f64>,
    pub failed: bool,
    /// why: `wait` says "power" for a train without any, which hides the train it could join. Left out when there is none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub train_ahead: bool,
}

/// why: one per exit, the earliest run still to enter there, so the view stays small however long the timetable is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExitArrivalView {
    pub gx: i32,
    pub gy: i32,
    pub headcode: String,
    pub description: String,
    pub due: SimTime,
}

/// why: a run still to start, from anywhere on the railway, so more than one can share an entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpcomingTrainView {
    #[serde(rename = "ref")]
    pub service_ref: ServiceRef,
    pub repeat: i64,
    pub headcode: String,
    pub description: String,
    pub due: SimTime,
    /// why: where the rear starts, to show on the map.
    pub gx: i32,
    pub gy: i32,
    pub from: String,
    pub rows: Vec<TrainTimetableRow>,
}

/// When an action is due. Written as `"now"` or a number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Due {
    Now,
    /// why: whole minutes, so 0 is under a minute.
    Minutes(f64),
}

impl Serialize for Due {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Now => serializer.serialize_str("now"),
            Self::Minutes(minutes) => serializer.serialize_f64(minutes),
        }
    }
}

impl<'de> Deserialize<'de> for Due {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        enum Word {
            Now,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Word(Word),
            Minutes(f64),
        }
        Ok(match Written::deserialize(deserializer)? {
            Written::Word(Word::Now) => Self::Now,
            Written::Minutes(minutes) => Self::Minutes(minutes),
        })
    }
}

/// why: a train's cell would change as it runs, so it is found by its id. One still to enter has only its exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ActionPlace {
    #[serde(rename_all = "camelCase")]
    Train {
        train_id: TrainId,
    },
    Exit(Cell),
}

/// why: kept to what is displayed, so the list is only sent again when it reads differently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionDueView {
    pub headcode: String,
    pub due: Due,
    #[serde(rename = "where")]
    pub place: ActionPlace,
    /// why: marks a train with a random delay. Left out otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delayed: bool,
}

/// why: the settings for things going wrong, which the player sees and changes in one place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisruptionsView {
    pub delays: DisruptionLevel,
    pub train_failure_hours: f64,
    pub failures: DisruptionLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureView {
    pub gx: i32,
    pub gy: i32,
    pub kind: FailureKind,
    /// why: a band and not a time, so it is only sent again when it reads differently.
    pub repair: RepairBand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalView {
    pub gx: i32,
    pub gy: i32,
    pub subtype: SignalType,
    /// why: same scale as `SimState::aspects`: 0 red through 3 green.
    pub aspect: i32,
    pub aspects: i32,
    pub calling_on: bool,
    pub failed: bool,
}

/// why: `a`–`b` is the rail the points lie on, which is what the route locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointsView {
    pub gx: i32,
    pub gy: i32,
    pub subtype: SwitchType,
    pub a: u8,
    pub b: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelCrossingView {
    pub subtype: StraightType,
    pub cells: Vec<Cell>,
    pub barriers: BarrierState,
    pub manual: bool,
    /// why: lowered by hand and left with no route or train over it, which the signaller is reminded of.
    pub forgotten: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteView {
    pub id: String,
    pub kind: RouteKind,
    pub segs: Vec<ViewSeg>,
}

/// why: track held after a cancel in front of a moving train, until `release_at` in timetable time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockedRouteView {
    pub id: String,
    pub segs: Vec<ViewSeg>,
    pub release_at: SimTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingRouteView {
    pub kind: RouteKind,
    pub segs: Vec<ViewSeg>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimView {
    pub time: SimTime,
    pub run: RunState,
    pub speed: f64,
    /// why: only the oldest, as they are shown one after the other.
    #[serde(deserialize_with = "Option::deserialize")]
    pub message: Option<SimMessage>,
    pub signals: Vec<SignalView>,
    pub points: Vec<PointsView>,
    pub level_crossings: Vec<LevelCrossingView>,
    pub routes: Vec<RouteView>,
    pub locked_routes: Vec<LockedRouteView>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub pending_route: Option<PendingRouteView>,
    pub trains: Vec<TrainView>,
    pub arrivals: Vec<ExitArrivalView>,
    /// why: soonest first.
    pub upcoming: Vec<UpcomingTrainView>,
    /// why: soonest first.
    pub actions_due: Vec<ActionDueView>,
    pub counters: Counters,
    pub scoring: ScoringBasis,
    pub disruptions: DisruptionsView,
    pub failures: Vec<FailureView>,
}

/// why: laid over the view it follows, this gives the next one. The clock,
/// trains and counters move on nearly every step, but the sections that may be
/// left out sit still for most of a session. A missing one has not changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimViewChanges {
    pub time: SimTime,
    pub run: RunState,
    pub speed: f64,
    pub message: Option<SimMessage>,
    pub trains: Vec<TrainView>,
    pub counters: Counters,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signals: Option<Vec<SignalView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<PointsView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_crossings: Option<Vec<LevelCrossingView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routes: Option<Vec<RouteView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked_routes: Option<Vec<LockedRouteView>>,
    /// Missing when it has not changed, and `Some(None)` when no route is being set any more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_route: Option<Option<PendingRouteView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrivals: Option<Vec<ExitArrivalView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upcoming: Option<Vec<UpcomingTrainView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actions_due: Option<Vec<ActionDueView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scoring: Option<ScoringBasis>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disruptions: Option<DisruptionsView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failures: Option<Vec<FailureView>>,
}
