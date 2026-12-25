//! Whether the places, start cells and exits a timetable names are on the railway.

use indexmap::IndexSet;

use super::{At, IssueCode, IssueList, TimetableIssue, joins};
use crate::js;
use crate::map::RailMap;
use crate::map::connectivity::{is_railway_complete, link_index_for_offset};
use crate::timetable::locations::{location_names, track_at_cell};
use crate::timetable::types::{Action, Cell, Timetable};
use crate::track::{Track, TrackKind, opposite_link};

/// why: locations, start cells, and exits are checked against the loaded
/// railway. "Joined" uses the connectivity report's reciprocal link, so the
/// timetable and the map agree.
pub fn validate_timetable_against_map(tt: &Timetable, map: &RailMap) -> Vec<TimetableIssue> {
    let mut out = IssueList::default();

    if !is_railway_complete(map) {
        out.warn(
            IssueCode::RailwayIncomplete,
            "The railway is not complete, so these checks may be judging a half-built map.",
            At::Timetable,
        );
    }

    let known: IndexSet<String> = location_names(map).into_iter().collect();
    for service in &tt.services {
        joins::check_join_starts_at_place(map, service, &mut out);
        for (i, action) in service.actions.iter().enumerate() {
            let at = At::Action(&service.reference, i);
            validate_action_against_map(map, &known, action, at, &mut out);
        }
    }

    out.issues
}

fn validate_action_against_map(
    map: &RailMap,
    known: &IndexSet<String>,
    action: &Action,
    at: At<'_>,
    out: &mut IssueList,
) {
    match action {
        Action::Stop(stop) => check_location(known, &stop.location, at, out),
        Action::Pass(pass) => check_location(known, &pass.location, at, out),
        Action::StartNew(start) => check_start_position(map, start.rear, start.front, out, at),
        Action::StartNewShuttle(start) => {
            check_start_position(map, start.rear, start.front, out, at);
        }
        Action::FinishExit(finish) => check_exits(map, &finish.exits, at, out),
        Action::StartFromSplit(_)
        | Action::StartNewService(_)
        | Action::StartShuttle(_)
        | Action::StartFromShuttle(_)
        | Action::ChangeDirection(_)
        | Action::FrontSplit(_)
        | Action::RearSplit(_)
        | Action::JoinedBy(_)
        | Action::ChangeDescription(_)
        | Action::ChangeMaxSpeed(_)
        | Action::FinishNewService(_)
        | Action::FinishJoin(_)
        | Action::FinishToShuttle(_)
        | Action::FinishRemainHere(_)
        | Action::FinishShuttleRemainHere(_)
        | Action::FinishShuttleNewService(_) => {}
    }
}

fn check_location(known: &IndexSet<String>, location: &str, at: At<'_>, out: &mut IssueList) {
    if !known.contains(js::trim(location)) {
        out.error(
            IssueCode::UnknownLocation,
            format!("There is nowhere called \"{location}\" on this railway."),
            at,
        );
    }
}

fn check_exits(map: &RailMap, exits: &[Cell], at: At<'_>, out: &mut IssueList) {
    if exits.is_empty() {
        out.error(
            IssueCode::NoExit,
            "A service leaving the map needs an exit.",
            at,
        );
    }
    for &cell in exits {
        let Cell { gx, gy } = cell;
        match track_in(map, cell) {
            None => out.error(
                IssueCode::ExitNotTrack,
                format!("There is no track at ({gx}, {gy})."),
                at,
            ),
            Some(track) if track.kind() != TrackKind::Exit => out.error(
                IssueCode::ExitNotExit,
                format!("The track at ({gx}, {gy}) is not an exit."),
                at,
            ),
            Some(_) => {}
        }
    }
}

fn track_in(map: &RailMap, cell: Cell) -> Option<&Track> {
    map.track(track_at_cell(map, cell)?)
}

fn check_start_position(map: &RailMap, rear: Cell, front: Cell, out: &mut IssueList, at: At<'_>) {
    let rear_track = track_in(map, rear);
    let front_track = track_in(map, front);
    let (Some(rear_track), Some(front_track)) = (rear_track, front_track) else {
        let missing = if rear_track.is_none() { rear } else { front };
        out.error(
            IssueCode::StartNotTrack,
            format!(
                "There is no track at ({}, {}) to start a train on.",
                missing.gx, missing.gy
            ),
            at,
        );
        return;
    };
    if std::ptr::eq(rear_track, front_track) {
        out.error(
            IssueCode::StartSameCell,
            "A train's rear and front must be different cells.",
            at,
        );
        return;
    }
    // why: a train placed nose-out of an exit would leave the map the instant it moved.
    if front_track.kind() == TrackKind::Exit {
        out.error(
            IssueCode::StartOnExit,
            "A train cannot start with its front on an exit.",
            at,
        );
    }
    if rear_track.has_level_crossing() || front_track.has_level_crossing() {
        out.error(
            IssueCode::StartOnLevelCrossing,
            "A train cannot start standing on a level crossing.",
            at,
        );
    }
    check_start_tracks_connected(rear, front, rear_track, front_track, out, at);
}

fn check_start_tracks_connected(
    rear: Cell,
    front: Cell,
    rear_track: &Track,
    front_track: &Track,
    out: &mut IssueList,
    at: At<'_>,
) {
    // why: neighbours are not joined — an H straight sits beside a V straight — so the start needs the reciprocal link.
    let offset = front
        .gx
        .checked_sub(rear.gx)
        .zip(front.gy.checked_sub(rear.gy));
    let Some(link) = offset.and_then(|(dx, dy)| link_index_for_offset(dx, dy)) else {
        out.error(
            IssueCode::StartNotAdjacent,
            format!(
                "({}, {}) and ({}, {}) are not next to each other.",
                rear.gx, rear.gy, front.gx, front.gy
            ),
            at,
        );
        return;
    };
    if !rear_track.has_link(link) || !front_track.has_link(opposite_link(link)) {
        out.error(
            IssueCode::StartNotJoined,
            format!(
                "The track at ({}, {}) does not join the track at ({}, {}).",
                rear.gx, rear.gy, front.gx, front.gy
            ),
            at,
        );
    }
}
