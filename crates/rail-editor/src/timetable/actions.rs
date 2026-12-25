//! The kinds of action the editor offers, how a row of each starts, and how it reads.

use rail_core::{
    js,
    timetable::{
        Action, ActionKind, Cell, ChangeDescription, ChangeDirection, ChangeMaxSpeed, FinishExit,
        FinishJoin, FinishNewService, FinishRemainHere, FinishShuttleNewService,
        FinishShuttleRemainHere, FinishToShuttle, JoinedBy, Pass, SimTime, Split, StartFromShuttle,
        StartFromSplit, StartNew, StartNewService, StartNewShuttle, StartShuttle, Stop,
        action_location, action_time, allows_warning, format_sim_time,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionGroup {
    Start,
    AlongTheWay,
    Finish,
}

impl ActionGroup {
    pub const ALL: [Self; 3] = [Self::Start, Self::AlongTheWay, Self::Finish];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::AlongTheWay => "Along the way",
            Self::Finish => "Finish",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionKindOption {
    pub kind: ActionKind,
    pub label: &'static str,
    pub group: ActionGroup,
}

const fn option(kind: ActionKind, label: &'static str, group: ActionGroup) -> ActionKindOption {
    ActionKindOption { kind, label, group }
}

/// The kinds in the order the editor lists them.
pub const ACTION_KIND_OPTIONS: [ActionKindOption; 21] = {
    use ActionGroup::{AlongTheWay, Finish, Start};
    use ActionKind as K;
    [
        option(K::StartNew, "Start a new train", Start),
        option(K::StartNewService, "Take over from another service", Start),
        option(K::StartFromSplit, "Start as a split portion", Start),
        option(K::StartNewShuttle, "Start a new shuttle train", Start),
        option(K::StartShuttle, "Start shuttle from feeder", Start),
        option(K::StartFromShuttle, "Take over from a shuttle", Start),
        option(K::Stop, "Stop at a location", AlongTheWay),
        option(K::Pass, "Pass a location", AlongTheWay),
        option(K::ChangeDirection, "Change direction", AlongTheWay),
        option(K::FrontSplit, "Split off the front", AlongTheWay),
        option(K::RearSplit, "Split off the rear", AlongTheWay),
        option(K::JoinedBy, "Wait to be joined", AlongTheWay),
        option(K::ChangeDescription, "Change the description", AlongTheWay),
        option(K::ChangeMaxSpeed, "Change the maximum speed", AlongTheWay),
        option(K::FinishNewService, "Hand over to a service", Finish),
        option(K::FinishJoin, "Join another train", Finish),
        option(K::FinishExit, "Leave the map", Finish),
        option(K::FinishRemainHere, "Remain here", Finish),
        option(K::FinishToShuttle, "Hand over to a shuttle", Finish),
        option(
            K::FinishShuttleRemainHere,
            "Repeat shuttle or remain here",
            Finish,
        ),
        option(
            K::FinishShuttleNewService,
            "Repeat shuttle or hand over",
            Finish,
        ),
    ]
};

pub fn action_kind_label(kind: ActionKind) -> &'static str {
    ACTION_KIND_OPTIONS
        .iter()
        .find(|option| option.kind == kind)
        .map_or(kind.as_str(), |option| option.label)
}

/// What a new action is made from. Each kind takes what it has a place for.
#[derive(Debug, Clone, Copy, Default)]
pub struct ActionSeed<'a> {
    pub time: Option<SimTime>,
    pub location: &'a str,
    pub other_ref: &'a str,
    pub cell: Option<Cell>,
}

struct Parts<'a> {
    time: SimTime,
    location: &'a str,
    from_ref: &'a str,
    next_ref: &'a str,
    other_ref: &'a str,
    rear: Cell,
    front: Cell,
}

const SIX_O_CLOCK: SimTime = 6.0 * 3600.0;

fn build(kind: ActionKind, parts: &Parts<'_>) -> Action {
    let Parts {
        time, rear, front, ..
    } = *parts;
    let warning = None;
    let location = parts.location.to_owned();
    let from_ref = parts.from_ref.to_owned();
    let next_ref = parts.next_ref.to_owned();
    let other_ref = parts.other_ref.to_owned();
    let split = |new_ref| Split {
        warning,
        time,
        new_ref,
        mass_percent: None,
        power_percent: None,
    };
    match kind {
        ActionKind::StartNew => Action::StartNew(StartNew {
            warning,
            time,
            rear,
            front,
            signaller_control: None,
        }),
        ActionKind::StartNewService => Action::StartNewService(StartNewService {
            warning,
            time,
            from_ref,
        }),
        ActionKind::StartFromSplit => Action::StartFromSplit(StartFromSplit {
            warning,
            time,
            from_ref,
        }),
        ActionKind::StartShuttle => Action::StartShuttle(StartShuttle {
            warning,
            time,
            from_ref,
            other_ref,
        }),
        ActionKind::StartFromShuttle => Action::StartFromShuttle(StartFromShuttle {
            warning,
            time,
            from_ref,
        }),
        ActionKind::StartNewShuttle => Action::StartNewShuttle(StartNewShuttle {
            warning,
            time,
            rear,
            front,
            other_ref,
        }),
        ActionKind::Stop => Action::Stop(Stop {
            warning,
            location,
            arrive: Some(time),
            depart: Some(time),
            min_dwell_seconds: None,
        }),
        ActionKind::Pass => Action::Pass(Pass {
            warning,
            time,
            location,
        }),
        ActionKind::ChangeDirection => Action::ChangeDirection(ChangeDirection { warning, time }),
        ActionKind::FrontSplit => Action::FrontSplit(split(next_ref)),
        ActionKind::RearSplit => Action::RearSplit(split(next_ref)),
        ActionKind::JoinedBy => Action::JoinedBy(JoinedBy {
            warning,
            time,
            other_ref,
        }),
        ActionKind::FinishJoin => Action::FinishJoin(FinishJoin {
            warning,
            time,
            other_ref,
        }),
        ActionKind::ChangeDescription => Action::ChangeDescription(ChangeDescription {
            warning,
            time,
            description: String::new(),
        }),
        ActionKind::ChangeMaxSpeed => Action::ChangeMaxSpeed(ChangeMaxSpeed {
            warning,
            time,
            max_speed_kmh: 120.0,
        }),
        ActionKind::FinishNewService => Action::FinishNewService(FinishNewService {
            warning,
            time,
            next_ref,
        }),
        ActionKind::FinishToShuttle => Action::FinishToShuttle(FinishToShuttle {
            warning,
            time,
            next_ref,
        }),
        ActionKind::FinishExit => Action::FinishExit(FinishExit {
            warning,
            time,
            exits: Vec::new(),
        }),
        ActionKind::FinishRemainHere => Action::FinishRemainHere(FinishRemainHere { warning }),
        ActionKind::FinishShuttleRemainHere => {
            Action::FinishShuttleRemainHere(FinishShuttleRemainHere {
                warning,
                time,
                other_ref,
            })
        }
        ActionKind::FinishShuttleNewService => {
            Action::FinishShuttleNewService(FinishShuttleNewService {
                warning,
                time,
                next_ref,
                other_ref,
            })
        }
    }
}

/// why: a fresh row is a valid action wherever that is possible, so the issue list fills as the user makes mistakes, not the moment they add a row.
pub fn create_action(kind: ActionKind, seed: ActionSeed<'_>) -> Action {
    let cell = seed.cell.unwrap_or(Cell { gx: 0, gy: 0 });
    build(
        kind,
        &Parts {
            time: seed.time.unwrap_or(SIX_O_CLOCK),
            location: seed.location,
            from_ref: seed.other_ref,
            next_ref: seed.other_ref,
            other_ref: seed.other_ref,
            rear: cell,
            front: Cell {
                gx: cell.gx.saturating_add(1),
                gy: cell.gy,
            },
        },
    )
}

fn from_ref(action: &Action) -> Option<&str> {
    match action {
        Action::StartNewService(a) => Some(&a.from_ref),
        Action::StartFromSplit(a) => Some(&a.from_ref),
        Action::StartShuttle(a) => Some(&a.from_ref),
        Action::StartFromShuttle(a) => Some(&a.from_ref),
        _ => None,
    }
}

fn next_ref(action: &Action) -> Option<&str> {
    match action {
        Action::FinishNewService(a) => Some(&a.next_ref),
        Action::FinishToShuttle(a) => Some(&a.next_ref),
        Action::FinishShuttleNewService(a) => Some(&a.next_ref),
        _ => None,
    }
}

fn other_ref(action: &Action) -> Option<&str> {
    match action {
        Action::StartShuttle(a) => Some(&a.other_ref),
        Action::StartNewShuttle(a) => Some(&a.other_ref),
        Action::JoinedBy(a) => Some(&a.other_ref),
        Action::FinishJoin(a) => Some(&a.other_ref),
        Action::FinishShuttleRemainHere(a) => Some(&a.other_ref),
        Action::FinishShuttleNewService(a) => Some(&a.other_ref),
        _ => None,
    }
}

fn cells(action: &Action) -> Option<(Cell, Cell)> {
    match action {
        Action::StartNew(a) => Some((a.rear, a.front)),
        Action::StartNewShuttle(a) => Some((a.rear, a.front)),
        _ => None,
    }
}

fn with_warning(mut action: Action) -> Action {
    let warning = match &mut action {
        Action::StartNew(a) => &mut a.warning,
        Action::StartFromSplit(a) => &mut a.warning,
        Action::StartNewService(a) => &mut a.warning,
        Action::StartNewShuttle(a) => &mut a.warning,
        Action::StartShuttle(a) => &mut a.warning,
        Action::StartFromShuttle(a) => &mut a.warning,
        Action::Stop(a) => &mut a.warning,
        Action::Pass(a) => &mut a.warning,
        Action::ChangeDirection(a) => &mut a.warning,
        Action::FrontSplit(a) | Action::RearSplit(a) => &mut a.warning,
        Action::JoinedBy(a) => &mut a.warning,
        Action::ChangeDescription(a) => &mut a.warning,
        Action::ChangeMaxSpeed(a) => &mut a.warning,
        Action::FinishNewService(a) => &mut a.warning,
        Action::FinishJoin(a) => &mut a.warning,
        Action::FinishToShuttle(a) => &mut a.warning,
        Action::FinishRemainHere(a) => &mut a.warning,
        Action::FinishExit(a) => &mut a.warning,
        Action::FinishShuttleRemainHere(a) => &mut a.warning,
        Action::FinishShuttleNewService(a) => &mut a.warning,
    };
    *warning = Some(true);
    action
}

/// why: the author is correcting the kind, so whatever the new one also has a place for is kept.
pub fn change_action_kind(
    action: &Action,
    kind: ActionKind,
    time_before: Option<SimTime>,
) -> Action {
    let (rear, front) = cells(action).unwrap_or((Cell { gx: 0, gy: 0 }, Cell { gx: 1, gy: 0 }));
    // why: a join names the train it meets and a shuttle the service it takes turns with, so one is never right for the other.
    let partner = other_ref(action)
        .filter(|_| (action.kind() == ActionKind::FinishJoin) == (kind == ActionKind::FinishJoin));
    let changed = build(
        kind,
        &Parts {
            time: action_time(action).or(time_before).unwrap_or(SIX_O_CLOCK),
            location: action_location(action).unwrap_or_default(),
            from_ref: from_ref(action).unwrap_or_default(),
            next_ref: next_ref(action).unwrap_or_default(),
            other_ref: partner.unwrap_or_default(),
            rear,
            front,
        },
    );
    if action.warning() && allows_warning(&changed) {
        with_warning(changed)
    } else {
        changed
    }
}

fn or_dash(reference: &str) -> &str {
    if reference.is_empty() {
        "\u{2014}"
    } else {
        reference
    }
}

fn or_nowhere(location: &str) -> &str {
    if location.is_empty() {
        "(nowhere)"
    } else {
        location
    }
}

fn cell_text(cell: Cell) -> String {
    format!("({}, {})", cell.gx, cell.gy)
}

/// One line that says what the action does.
pub fn describe_action(action: &Action) -> String {
    let timed = |time: SimTime, text: String| format!("{} {text}", format_sim_time(time, false));
    match action {
        Action::Stop(a) => {
            let times: Vec<String> = [a.arrive, a.depart]
                .into_iter()
                .flatten()
                .map(|time| format_sim_time(time, false))
                .collect();
            let line = format!("{} {}", times.join("\u{2013}"), or_nowhere(&a.location));
            js::trim(&line).to_owned()
        }
        Action::Pass(a) => timed(a.time, format!("pass {}", or_nowhere(&a.location))),
        Action::ChangeDirection(_) => action_kind_label(action.kind()).to_owned(),
        Action::StartNew(a) => timed(a.time, format!("new train at {}", cell_text(a.rear))),
        Action::StartNewService(a) => timed(a.time, format!("from {}", or_dash(&a.from_ref))),
        Action::StartFromSplit(a) => timed(a.time, format!("from {}", or_dash(&a.from_ref))),
        Action::StartNewShuttle(a) => timed(
            a.time,
            format!("shuttle \u{2194} {}", or_dash(&a.other_ref)),
        ),
        Action::StartShuttle(a) => timed(
            a.time,
            format!(
                "shuttle from {} \u{2194} {}",
                or_dash(&a.from_ref),
                or_dash(&a.other_ref)
            ),
        ),
        Action::StartFromShuttle(a) => {
            timed(a.time, format!("from shuttle {}", or_dash(&a.from_ref)))
        }
        Action::FrontSplit(a) | Action::RearSplit(a) => {
            timed(a.time, format!("split \u{2192} {}", or_dash(&a.new_ref)))
        }
        Action::JoinedBy(a) => timed(a.time, format!("joined by {}", or_dash(&a.other_ref))),
        Action::FinishJoin(a) => timed(a.time, format!("join {}", or_dash(&a.other_ref))),
        Action::FinishNewService(a) => timed(a.time, format!("\u{2192} {}", or_dash(&a.next_ref))),
        Action::FinishToShuttle(a) => {
            timed(a.time, format!("\u{2192} shuttle {}", or_dash(&a.next_ref)))
        }
        Action::FinishExit(a) => {
            let exits: Vec<String> = a.exits.iter().copied().map(cell_text).collect();
            let exits = exits.join(" or ");
            timed(a.time, format!("exit {}", or_dash(&exits)))
        }
        Action::FinishRemainHere(_) => "remain here".to_owned(),
        Action::FinishShuttleRemainHere(a) => timed(
            a.time,
            format!("shuttle \u{2194} {}", or_dash(&a.other_ref)),
        ),
        Action::FinishShuttleNewService(a) => timed(
            a.time,
            format!(
                "shuttle \u{2194} {} \u{2192} {}",
                or_dash(&a.other_ref),
                or_dash(&a.next_ref)
            ),
        ),
        Action::ChangeDescription(a) => timed(a.time, format!("\"{}\"", a.description)),
        Action::ChangeMaxSpeed(a) => timed(
            a.time,
            format!("max {} km/h", js::number_to_string(a.max_speed_kmh)),
        ),
    }
}

#[cfg(test)]
mod tests;
