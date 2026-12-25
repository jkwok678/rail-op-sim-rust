//! How late the arrivals that have not happened are, for the score.

use indexmap::IndexSet;
use rail_core::timetable::{Action, Service, SimTime, action_time, is_start_action, repeat_offset};

use crate::context::Reader;
use crate::types::{
    BarrierState, LogLine, MaxLateness, RunStatus, ScoringBasis, TrainStatus, Unreached,
};

impl Unreached {
    fn add(&mut self, booked: SimTime) {
        self.count += 1.0;
        self.booked_sum += booked;
    }
}

fn add_unreached_from(
    total: &mut Unreached,
    service: &Service,
    repeat: i64,
    from_index: usize,
    now: SimTime,
) {
    let offset = repeat_offset(service, repeat);
    for action in service.actions.iter().skip(from_index) {
        let Action::Stop(stop) = action else { continue };
        let Some(arrive) = stop.arrive else { continue };
        let booked = arrive + offset;
        if booked < now {
            total.add(booked);
        }
    }
}

fn add_running_unreached(total: &mut Unreached, reader: Reader<'_>) {
    let state = reader.state;
    for train in &state.trains {
        let w = &train.working;
        // why: RailOS leaves out every later arrival of a train standing at a stop, not only the one it is at.
        if w.done || train.status == TrainStatus::Dwelling {
            continue;
        }
        if let Some(service) = reader.services.get(&w.service) {
            add_unreached_from(total, service, w.repeat, w.index, state.time);
        }
    }
}

fn add_booked_before(total: &mut Unreached, service: &Service, repeat: i64, now: SimTime) {
    let offset = repeat_offset(service, repeat);
    for action in &service.actions {
        let (arrive, depart) = match action {
            Action::Stop(stop) => (stop.arrive, stop.depart),
            _ => (None, None),
        };
        // why: RailOS stops at the first booked time still ahead, so a stop is counted only once its departure has passed as well.
        let ahead = [action_time(action), arrive, depart]
            .into_iter()
            .flatten()
            .any(|t| t + offset > now);
        if ahead {
            break;
        }
        if let Some(arrive) = arrive
            && arrive + offset < now
        {
            total.add(arrive + offset);
        }
    }
}

fn add_pending_unreached(total: &mut Unreached, reader: Reader<'_>) {
    for run in &reader.state.runs {
        if run.status != RunStatus::Pending {
            continue;
        }
        if let Some(service) = reader.services.get(&run.service) {
            add_booked_before(total, service, run.repeat, reader.state.time);
        }
    }
}

fn takeover_start(service: &Service) -> Option<(SimTime, i64)> {
    let first = service.actions.first()?;
    if !is_start_action(first) || matches!(first, Action::StartNew(_)) {
        return None;
    }
    // why: a shuttle's first repeat is the train RailOS creates, and has a run.
    let from = i64::from(matches!(first, Action::StartNewShuttle(_)));
    Some((action_time(first)?, from))
}

fn add_service_takeover_unreached(
    total: &mut Unreached,
    service: &Service,
    taken: &IndexSet<(&str, i64)>,
    now: SimTime,
) {
    let Some((time, from)) = takeover_start(service) else {
        return;
    };
    let repeats = 1 + service.repeat.map_or(0, |r| r.count);
    for repeat in from..repeats {
        // why: later repeats start later still, so RailOS stops at the first one not yet due.
        if time + repeat_offset(service, repeat) > now {
            break;
        }
        if !taken.contains(&(service.reference.as_str(), repeat)) {
            add_booked_before(total, service, repeat, now);
        }
    }
}

fn add_takeover_unreached(total: &mut Unreached, reader: Reader<'_>) {
    // why: a service that takes over a train has no run, so RailOS's not-started check is made from what was taken over. A session saved before that was kept cannot say, so it counts none of them.
    let Some(taken_over) = &reader.state.taken_over else {
        return;
    };
    let taken = taken_over
        .iter()
        .map(|w| (w.service.as_str(), w.repeat))
        .collect();
    for service in reader.services.services() {
        add_service_takeover_unreached(total, service, &taken, reader.state.time);
    }
}

/// why: RailOS `CalcOperatingAndNotStartedTrainLateness`. Arrivals booked before
/// now that have not happened. Worked out from the state when a view is sent, and never stored.
fn unreached_arrivals(reader: Reader<'_>) -> Unreached {
    let mut total = Unreached::default();
    add_running_unreached(&mut total, reader);
    add_pending_unreached(&mut total, reader);
    add_takeover_unreached(&mut total, reader);
    total
}

/// why: the barriers' spells so far are in the counters; these are the ones still going when the summary is read.
fn crossings_down_since(reader: Reader<'_>) -> Vec<SimTime> {
    let crossings = reader.state.crossings.iter();
    crossings
        .filter(|c| c.barriers == BarrierState::Down)
        .map(|c| c.down_since)
        .collect()
}

/// The minutes of a line that ends in, say, `12 minutes late`.
fn minutes_late(text: &str) -> Option<f64> {
    let before = text.strip_suffix(" minutes late")?;
    let digits = before.trim_end_matches(|c: char| c.is_ascii_digit());
    before.strip_prefix(digits)?.parse().ok()
}

/// why: RailOS `CalculateMaxLateness` reads its own log back. A single minute
/// only counts while nothing later has been found, and a tie keeps the first line.
pub fn scan_max_lateness(found: &mut MaxLateness, lines: &[LogLine]) {
    for LogLine { text, .. } in lines {
        // why: lengths are in the characters JavaScript counts, so that a station name with an accent or an emoji is measured alike.
        let longer_than = |n| text.encode_utf16().nth(n).is_some();
        let mins = if found.mins == 0.0 && text.ends_with("minute late") && longer_than(14) {
            1.0
        } else {
            match minutes_late(text) {
                Some(mins) if mins > found.mins && longer_than(25) => mins,
                _ => continue,
            }
        };
        *found = MaxLateness {
            mins,
            line: Some(text.clone()),
        };
    }
}

/// The greatest lateness in a log, kept up as the log grows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MaxLatenessTracker {
    found: MaxLateness,
    scanned: usize,
}

impl MaxLatenessTracker {
    /// why: `carried` is the greatest of the lines a resumed session no longer holds.
    pub fn new(carried: MaxLateness) -> Self {
        Self {
            found: carried,
            scanned: 0,
        }
    }

    /// Takes the whole log each time.
    ///
    /// why: the log only grows, so each call reads just the lines added since the last.
    pub fn update(&mut self, lines: &[LogLine]) -> &MaxLateness {
        scan_max_lateness(&mut self.found, lines.get(self.scanned..).unwrap_or(&[]));
        self.scanned = lines.len();
        &self.found
    }

    /// The greatest as of the last `update`.
    pub fn greatest(&self) -> &MaxLateness {
        &self.found
    }
}

pub fn scoring_basis(reader: Reader<'_>, max_lateness: &MaxLateness) -> ScoringBasis {
    ScoringBasis {
        unreached: unreached_arrivals(reader),
        crossings_down_since: crossings_down_since(reader),
        max_lateness: max_lateness.clone(),
    }
}

#[cfg(test)]
mod tests;
