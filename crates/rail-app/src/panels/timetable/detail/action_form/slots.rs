//! The fields each kind of action has, and where each is kept in the action.

use rail_core::timetable::{Action, ActionKind, Cell, SimTime};
use rail_editor::timetable::PickField;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slot {
    Time,
    Rear,
    Front,
    From,
    Partner,
    Other,
    Next,
    NewRef,
    Location,
    Arrive,
    Depart,
    Dwell,
    Mass,
    Power,
    Description,
    Speed,
}

/// The fields of a kind, in order. Two in a row sit side by side.
pub(super) fn layout(kind: ActionKind) -> &'static [&'static [Slot]] {
    use ActionKind as K;
    use Slot::*;
    match kind {
        K::StartNew => &[&[Time], &[Rear], &[Front]],
        K::StartNewShuttle => &[&[Time], &[Rear], &[Front], &[Partner]],
        K::StartNewService | K::StartFromSplit | K::StartFromShuttle => &[&[Time], &[From]],
        K::StartShuttle => &[&[Time], &[From], &[Partner]],
        K::Stop => &[&[Location], &[Arrive, Depart], &[Dwell]],
        K::Pass => &[&[Time], &[Location]],
        K::ChangeDirection | K::FinishExit => &[&[Time]],
        K::FrontSplit | K::RearSplit => &[&[Time], &[NewRef], &[Mass, Power]],
        K::JoinedBy | K::FinishJoin => &[&[Time], &[Other]],
        K::ChangeDescription => &[&[Time], &[Description]],
        K::ChangeMaxSpeed => &[&[Time], &[Speed]],
        K::FinishNewService | K::FinishToShuttle => &[&[Time], &[Next]],
        K::FinishShuttleRemainHere => &[&[Time], &[Partner]],
        K::FinishShuttleNewService => &[&[Time], &[Partner], &[Next]],
        K::FinishRemainHere => &[],
    }
}

pub(super) fn label_of(slot: Slot, kind: ActionKind) -> &'static str {
    match slot {
        Slot::Time => "Time",
        Slot::Rear => "Rear",
        Slot::Front => "Front",
        Slot::From => match kind {
            ActionKind::StartShuttle => "From feeder service",
            ActionKind::StartFromShuttle => "From shuttle service",
            _ => "From service",
        },
        Slot::Partner => "Shuttle partner",
        Slot::Other => "Other service",
        Slot::Next if kind == ActionKind::FinishToShuttle => "Shuttle service",
        Slot::Next => "Next service",
        Slot::NewRef => "Portion becomes",
        Slot::Location => "Location",
        Slot::Arrive => "Arrive",
        Slot::Depart => "Depart",
        Slot::Dwell => "Minimum dwell (s)",
        Slot::Mass => "Its share of mass (%)",
        Slot::Power => "Its share of power (%)",
        Slot::Description => "New description",
        Slot::Speed => "Maximum speed (km/h)",
    }
}

pub(super) fn id_of(slot: Slot) -> &'static str {
    match slot {
        Slot::Time => "action-time",
        Slot::Rear => "action-rear",
        Slot::Front => "action-front",
        Slot::From => "action-from",
        Slot::Partner => "action-partner",
        Slot::Other => "action-other",
        Slot::Next => "action-next",
        Slot::NewRef => "action-new",
        Slot::Location => "action-location",
        Slot::Arrive => "action-arrive",
        Slot::Depart => "action-depart",
        Slot::Dwell => "action-dwell",
        Slot::Mass => "action-mass",
        Slot::Power => "action-power",
        Slot::Description => "action-description",
        Slot::Speed => "action-speed",
    }
}

pub(super) fn time_of(action: &Action, slot: Slot) -> Option<SimTime> {
    match (action, slot) {
        (Action::Stop(a), Slot::Arrive) => a.arrive,
        (Action::Stop(a), Slot::Depart) => a.depart,
        _ => rail_core::timetable::action_time(action),
    }
}

pub(super) fn set_time(action: &mut Action, slot: Slot, time: SimTime) {
    match action {
        Action::Stop(a) if slot == Slot::Arrive => a.arrive = Some(time),
        Action::Stop(a) if slot == Slot::Depart => a.depart = Some(time),
        Action::Stop(_) | Action::FinishRemainHere(_) => {}
        Action::StartNew(a) => a.time = time,
        Action::StartFromSplit(a) => a.time = time,
        Action::StartNewService(a) => a.time = time,
        Action::StartNewShuttle(a) => a.time = time,
        Action::StartShuttle(a) => a.time = time,
        Action::StartFromShuttle(a) => a.time = time,
        Action::Pass(a) => a.time = time,
        Action::ChangeDirection(a) => a.time = time,
        Action::FrontSplit(a) | Action::RearSplit(a) => a.time = time,
        Action::JoinedBy(a) => a.time = time,
        Action::ChangeDescription(a) => a.time = time,
        Action::ChangeMaxSpeed(a) => a.time = time,
        Action::FinishNewService(a) => a.time = time,
        Action::FinishJoin(a) => a.time = time,
        Action::FinishToShuttle(a) => a.time = time,
        Action::FinishExit(a) => a.time = time,
        Action::FinishShuttleRemainHere(a) => a.time = time,
        Action::FinishShuttleNewService(a) => a.time = time,
    }
}

/// The word or words a slot holds: a headcode, a location or a description.
pub(super) fn text_of(action: &mut Action, slot: Slot) -> Option<&mut String> {
    match (action, slot) {
        (Action::StartNewService(a), Slot::From) => Some(&mut a.from_ref),
        (Action::StartFromSplit(a), Slot::From) => Some(&mut a.from_ref),
        (Action::StartShuttle(a), Slot::From) => Some(&mut a.from_ref),
        (Action::StartFromShuttle(a), Slot::From) => Some(&mut a.from_ref),
        (Action::StartShuttle(a), Slot::Partner) => Some(&mut a.other_ref),
        (Action::StartNewShuttle(a), Slot::Partner) => Some(&mut a.other_ref),
        (Action::FinishShuttleRemainHere(a), Slot::Partner) => Some(&mut a.other_ref),
        (Action::FinishShuttleNewService(a), Slot::Partner) => Some(&mut a.other_ref),
        (Action::JoinedBy(a), Slot::Other) => Some(&mut a.other_ref),
        (Action::FinishJoin(a), Slot::Other) => Some(&mut a.other_ref),
        (Action::FinishNewService(a), Slot::Next) => Some(&mut a.next_ref),
        (Action::FinishToShuttle(a), Slot::Next) => Some(&mut a.next_ref),
        (Action::FinishShuttleNewService(a), Slot::Next) => Some(&mut a.next_ref),
        (Action::FrontSplit(a) | Action::RearSplit(a), Slot::NewRef) => Some(&mut a.new_ref),
        (Action::Stop(a), Slot::Location) => Some(&mut a.location),
        (Action::Pass(a), Slot::Location) => Some(&mut a.location),
        (Action::ChangeDescription(a), Slot::Description) => Some(&mut a.description),
        _ => None,
    }
}

pub(super) fn number_of(action: &Action, slot: Slot) -> Option<f64> {
    match (action, slot) {
        (Action::Stop(a), Slot::Dwell) => Some(a.min_dwell_seconds.unwrap_or(0.0)),
        (Action::FrontSplit(a) | Action::RearSplit(a), Slot::Mass) => {
            Some(a.mass_percent.unwrap_or(50.0))
        }
        (Action::FrontSplit(a) | Action::RearSplit(a), Slot::Power) => {
            Some(a.power_percent.unwrap_or(50.0))
        }
        (Action::ChangeMaxSpeed(a), Slot::Speed) => Some(a.max_speed_kmh),
        _ => None,
    }
}

pub(super) fn set_number(action: &mut Action, slot: Slot, n: f64) {
    match (action, slot) {
        (Action::Stop(a), Slot::Dwell) => a.min_dwell_seconds = Some(n),
        (Action::FrontSplit(a) | Action::RearSplit(a), Slot::Mass) => a.mass_percent = Some(n),
        (Action::FrontSplit(a) | Action::RearSplit(a), Slot::Power) => a.power_percent = Some(n),
        (Action::ChangeMaxSpeed(a), Slot::Speed) => a.max_speed_kmh = n,
        _ => {}
    }
}

pub(super) fn cell_of(action: &mut Action, slot: Slot) -> Option<&mut Cell> {
    match (action, slot) {
        (Action::StartNew(a), Slot::Rear) => Some(&mut a.rear),
        (Action::StartNew(a), Slot::Front) => Some(&mut a.front),
        (Action::StartNewShuttle(a), Slot::Rear) => Some(&mut a.rear),
        (Action::StartNewShuttle(a), Slot::Front) => Some(&mut a.front),
        _ => None,
    }
}

pub(super) fn pick_field(slot: Slot) -> PickField {
    if slot == Slot::Front {
        PickField::Front
    } else {
        PickField::Rear
    }
}
