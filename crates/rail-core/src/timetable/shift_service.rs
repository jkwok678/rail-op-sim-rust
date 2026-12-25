//! Moving a whole service earlier or later.

use super::time::SimTime;
use super::types::{Action, Service, action_time};

/// why: 95:59 is the last minute RailOS accepts, and our times may hold seconds within it.
const END_OF_TIMES: SimTime = 96.0 * 60.0 * 60.0;

/// why: the time as booked before the shift, which is the one the author can see.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutOfRange {
    pub time: SimTime,
}

fn booked_times(action: &Action) -> [Option<SimTime>; 2] {
    match action {
        Action::Stop(stop) => [stop.arrive, stop.depart],
        _ => [action_time(action), None],
    }
}

pub fn shift_action(action: &Action, seconds: f64) -> Action {
    let mut shifted = action.clone();
    if let Action::Stop(stop) = &mut shifted {
        stop.arrive = stop.arrive.map(|time| time + seconds);
        stop.depart = stop.depart.map(|time| time + seconds);
    } else if let Some(time) = shifted.time_mut() {
        *time += seconds;
    }
    shifted
}

/// why: all or nothing, as in RailOS, because moving only some times would change the journey.
pub fn shift_service(service: &Service, seconds: f64) -> Result<Service, OutOfRange> {
    let out_of_range = service
        .actions
        .iter()
        .flat_map(booked_times)
        .flatten()
        .find(|time| !(0.0..END_OF_TIMES).contains(&(time + seconds)));
    if let Some(time) = out_of_range {
        return Err(OutOfRange { time });
    }
    Ok(Service {
        actions: service
            .actions
            .iter()
            .map(|action| shift_action(action, seconds))
            .collect(),
        ..service.clone()
    })
}
