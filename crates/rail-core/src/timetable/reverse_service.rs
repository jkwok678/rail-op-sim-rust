//! The return journey of a service.

use super::stop_times::{StopTimes, read_stop_times};
use super::time::SimTime;
use super::types::{
    Action, FinishNewService, Service, StartNewService, Stop, action_end_time, action_time,
    is_intermediate_action,
};

/// why: another service answers these links at the old time, so the author has to choose again. A new kind is a compile error until it is listed.
fn blank_links(action: &mut Action) {
    match action {
        Action::FrontSplit(split) | Action::RearSplit(split) => split.new_ref.clear(),
        Action::JoinedBy(join) => join.other_ref.clear(),
        Action::Stop(_)
        | Action::Pass(_)
        | Action::ChangeDirection(_)
        | Action::ChangeDescription(_)
        | Action::ChangeMaxSpeed(_)
        | Action::StartNew(_)
        | Action::StartFromSplit(_)
        | Action::StartNewService(_)
        | Action::StartNewShuttle(_)
        | Action::StartShuttle(_)
        | Action::StartFromShuttle(_)
        | Action::FinishNewService(_)
        | Action::FinishJoin(_)
        | Action::FinishToShuttle(_)
        | Action::FinishRemainHere(_)
        | Action::FinishExit(_)
        | Action::FinishShuttleRemainHere(_)
        | Action::FinishShuttleNewService(_) => {}
    }
}

fn reverse_action(
    action: &Action,
    stop_times: Option<StopTimes>,
    mirror: impl Fn(SimTime) -> SimTime,
) -> Action {
    if let Action::Stop(stop) = action {
        return Action::Stop(Stop {
            warning: None,
            location: stop.location.clone(),
            arrive: stop_times.and_then(|times| times.depart).map(&mirror),
            depart: stop_times.and_then(|times| times.arrive).map(&mirror),
            min_dwell_seconds: None,
        });
    }
    let mut reversed = action.clone();
    blank_links(&mut reversed);
    reversed.clear_warning();
    if let Some(time) = reversed.time_mut() {
        *time = mirror(*time);
    }
    reversed
}

/// why: as RailOS's Invert, it starts at 00:00, ready to be moved to its real time. RailOS leaves its start and finish as text to fill in; a blank link is the nearest a service can hold.
pub fn reverse_service(service: &Service) -> Service {
    let end = service
        .actions
        .iter()
        .rev()
        .find_map(action_end_time)
        .unwrap_or(0.0);
    let mirror = |time: SimTime| end - time;
    let start_time = match service.actions.first() {
        Some(Action::Stop(_)) | None => end,
        Some(start) => action_time(start).unwrap_or(end),
    };
    let mut actions = vec![Action::StartNewService(StartNewService {
        warning: None,
        time: 0.0,
        from_ref: String::new(),
    })];
    actions.extend(
        service
            .actions
            .iter()
            .zip(read_stop_times(service, None))
            .rev()
            .filter(|(action, _)| is_intermediate_action(action))
            .map(|(action, stop_times)| reverse_action(action, stop_times, mirror)),
    );
    actions.push(Action::FinishNewService(FinishNewService {
        warning: None,
        time: mirror(start_time),
        next_ref: String::new(),
    }));
    Service {
        reference: service.reference.clone(),
        description: None,
        train: service.train,
        actions,
        repeat: None,
    }
}
