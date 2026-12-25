//! Whether a train that joins another stands at a named place first.

use super::{At, IssueCode, IssueList, last_index};
use crate::map::RailMap;
use crate::timetable::locations::{track_at_cell, track_location};
use crate::timetable::types::{Action, Service, is_start_action};
use crate::track::TrackKind;

/// why: RailOS joins trains only at a named place, which it takes from the last
/// arrival or start, so whatever happens on the spot in between is passed over.
fn reaches_join_by(service: &Service) -> Option<&Action> {
    if !matches!(service.actions.last(), Some(Action::FinishJoin(_))) {
        return None;
    }
    service
        .actions
        .iter()
        .rfind(|a| matches!(a, Action::Stop(_) | Action::Pass(_)) || is_start_action(a))
}

fn starts_moving(service: &Service) -> bool {
    service
        .train
        .is_some_and(|train| train.start_speed_kmh > 0.0)
}

fn report_join_needs_stop(service: &Service, out: &mut IssueList) {
    let reference = service.reference.as_str();
    out.error(
        IssueCode::JoinNeedsStop,
        format!(
            "\"{reference}\" must stop at a named place, or start at rest there, before it can join another train."
        ),
        At::Action(reference, last_index(service)),
    );
}

/// why: where a train starts needs the map, so that half is checked against it.
pub(super) fn check_join_is_reached(service: &Service, out: &mut IssueList) {
    let running = match reaches_join_by(service) {
        Some(Action::Pass(_)) => true,
        Some(Action::StartNew(_)) => starts_moving(service),
        _ => false,
    };
    if running {
        report_join_needs_stop(service, out);
    }
}

/// why: as in RailOS, a train with its rear on an exit is still coming in, so it is not standing anywhere.
pub(super) fn check_join_starts_at_place(map: &RailMap, service: &Service, out: &mut IssueList) {
    let Some(Action::StartNew(start)) = reaches_join_by(service) else {
        return;
    };
    if starts_moving(service) {
        return;
    }
    let (Some(rear), Some(front)) = (
        track_at_cell(map, start.rear),
        track_at_cell(map, start.front),
    ) else {
        return; // why: already reported as a start with no track.
    };
    let named = track_location(map, rear).or_else(|| track_location(map, front));
    let coming_in = map
        .track(rear)
        .is_some_and(|track| track.kind() == TrackKind::Exit);
    if named.is_none() || coming_in {
        report_join_needs_stop(service, out);
    }
}
