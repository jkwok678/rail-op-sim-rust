//! The short texts the panels make from the timetable.

use rail_core::timetable::{
    MAX_RUNS, RepeatGroup, Service, SimTime, Timetable, TimetableIssue, action_end_time,
    action_location, action_time, format_sim_time, has_errors, run_total,
};

/// The second line of a service in the list.
pub fn summarise_service(service: &Service) -> String {
    let locations: Vec<&str> = service
        .actions
        .iter()
        .filter_map(action_location)
        .filter(|name| !name.is_empty())
        .collect();
    let when = service
        .actions
        .first()
        .and_then(action_time)
        .map_or_else(String::new, |time| {
            format!("{} ", format_sim_time(time, false))
        });
    match locations.as_slice() {
        [] => format!(
            "{when}{}",
            service.description.as_deref().unwrap_or("\u{2014}")
        ),
        [only] => format!("{when}{only}"),
        [first, .., last] => format!("{when}{first} \u{2192} {last}"),
    }
}

/// The hint on the Reverse button.
pub fn reverse_hint(service: &Service, has_problems: bool) -> &'static str {
    if service.actions.len() < 2 {
        "Only a service with two or more actions can be reversed"
    } else if has_problems {
        "Fix this service's problems before reversing it"
    } else {
        "Add this service in reverse below. Its times start at 00:00, so use Later to move them, then choose its start and finish"
    }
}

/// Why the repeats cannot be expanded, when they cannot.
pub fn refusal_of(group: Option<&RepeatGroup<'_>>, has_problems: bool) -> Option<String> {
    let Some(group) = group else {
        return Some("This service does not repeat".to_owned());
    };
    // why: this is one of the timetable's problems too, and says more than that there are some.
    if let Some(mismatch) = group.mismatch {
        return Some(format!(
            "{} is linked to these repeats but does not repeat in the same way",
            mismatch.reference
        ));
    }
    if has_problems {
        return Some("Fix the timetable's problems before expanding repeats".to_owned());
    }
    (group.services_after > MAX_RUNS)
        .then(|| "Expanding would give more than 20,000 services".to_owned())
}

/// What expanding the repeats will make.
pub fn outcome_of(reference: &str, group: &RepeatGroup<'_>) -> String {
    let others = match group.services.len().saturating_sub(1) {
        0 => String::new(),
        1 => " and 1 linked service".to_owned(),
        linked => format!(" and {linked} linked services"),
    };
    format!("{reference}{others} will become {} services.", group.total)
}

/// why: "Remain here" has no time, so a finish chosen in its place takes the one before it.
pub fn time_before(service: &Service, index: usize) -> Option<SimTime> {
    action_end_time(service.actions.get(index.checked_sub(1)?)?)
}

/// why: a timetable with a fault in it cannot be run, nor written out run by run, and nor can one with too many runs.
pub fn unusable_timetable_reason(
    timetable: &Timetable,
    issues: &[TimetableIssue],
) -> Option<&'static str> {
    if timetable.services.is_empty() {
        Some("Write a timetable first")
    } else if has_errors(issues) {
        Some("Fix the timetable's errors first")
    } else if run_total(timetable) > MAX_RUNS {
        Some("The timetable has more than 20,000 runs in all")
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
