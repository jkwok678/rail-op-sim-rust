//! Telling a stop's arrival from its departure.

use super::time::SimTime;
use super::types::{Action, Service};

pub fn is_lone_time(action: &Action) -> bool {
    matches!(action, Action::Stop(stop) if stop.arrive.is_none() || stop.depart.is_none())
}

/// why: what only a train on the move can do next, by RailOS's own order of events.
fn needs_moving(action: &Action) -> bool {
    match action {
        Action::Pass(_) | Action::FinishExit(_) => true,
        Action::Stop(_) => !is_lone_time(action),
        _ => false,
    }
}

/// why: RailOS looks at the track a new train starts on. The timetable alone shows the same, since a train already at its first stop can only leave it.
pub fn starts_standing(service: &Service) -> bool {
    let mut actions = service.actions.iter();
    let (Some(Action::StartNew(_)), Some(first)) = (actions.next(), actions.next()) else {
        return true;
    };
    let start_speed = service.train.map_or(0.0, |train| train.start_speed_kmh);
    if start_speed > 0.0 || needs_moving(first) {
        return false;
    }
    let (Action::Stop(first), Some(second)) = (first, actions.next()) else {
        return true;
    };
    needs_moving(second)
        || matches!(second, Action::Stop(second) if second.location != first.location)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopTimes {
    pub arrive: Option<SimTime>,
    pub depart: Option<SimTime>,
}

/// why: a lone time can be stored under the wrong label, because a `.ttb` gives
/// it none. As in the engine, a lone time where the train already stands is its
/// departure, and anywhere else its arrival. In step with `actions`, and nothing
/// for an action that is not a stop.
///
/// `taken_over_at` is where the service before left the train. Without it, a train
/// that starts standing is taken to be at its first stop.
pub fn read_stop_times(service: &Service, taken_over_at: Option<&str>) -> Vec<Option<StopTimes>> {
    let first_stop = service.actions.iter().find_map(|action| match action {
        Action::Stop(stop) => Some(stop.location.as_str()),
        _ => None,
    });
    let mut standing_at = first_stop
        .filter(|_| starts_standing(service))
        .map(|location| taken_over_at.unwrap_or(location));
    service
        .actions
        .iter()
        .map(|action| {
            if matches!(action, Action::Pass(_)) {
                standing_at = None;
            }
            let Action::Stop(stop) = action else {
                return None;
            };
            let (arrive, depart) = (stop.arrive, stop.depart);
            if !is_lone_time(action) {
                standing_at = None;
                return Some(StopTimes { arrive, depart });
            }
            let time = arrive.or(depart);
            if standing_at == Some(stop.location.as_str()) {
                standing_at = None;
                return Some(StopTimes {
                    arrive: None,
                    depart: time,
                });
            }
            standing_at = Some(&stop.location);
            Some(StopTimes {
                arrive: time,
                depart: None,
            })
        })
        .collect()
}
