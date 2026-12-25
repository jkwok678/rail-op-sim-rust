//! What RailOS's timetable analysis looks for: trains close together, crowded places and doubtful changes of direction.

mod analysis_file;
mod clashes;
mod directions;
mod facing_buffers;
mod occupancy;
mod platforms;

use std::cmp::Ordering;
use std::sync::LazyLock;

use icu_collator::CollatorBorrowed;
use icu_collator::options::CollatorOptions;

use super::locations::{describe_cell, track_at_cell, track_location};
use super::types::{Action, Timetable};
use super::working_lines::cell_text;
use super::workings::{Place, Working, workings_of};
use crate::map::RailMap;

pub use analysis_file::timetable_analysis_file;
pub use clashes::{ClashCheck, ClashRanges, ClashRow, ClashTrain};
pub use directions::{DirectionCheck, DirectionFinding, check_directions};
pub use facing_buffers::faces_buffers;
pub use occupancy::{OccupancyRow, PresentTrain};
pub use platforms::count_platforms;

/// `String.localeCompare`.
fn locale_compare(a: &str, b: &str) -> Ordering {
    static COLLATOR: LazyLock<Option<CollatorBorrowed<'static>>> = LazyLock::new(|| {
        CollatorBorrowed::try_new(Default::default(), CollatorOptions::default()).ok()
    });
    // why: the root collation is built in, so this is only a fallback in name.
    COLLATOR
        .as_ref()
        .map_or_else(|| a.cmp(b), |collator| collator.compare(a, b))
}

/// why: one field for each check, so another can be added without changing how the first is read.
#[derive(Debug, Clone, PartialEq)]
pub struct TimetableAnalysis {
    pub arrivals: ClashCheck,
    pub departures: ClashCheck,
    pub occupancy: Vec<OccupancyRow>,
    pub directions: Vec<DirectionFinding>,
}

fn is_signaller_controlled(working: &Working<'_>) -> bool {
    matches!(
        working.events.first().map(|event| event.action),
        Some(Action::StartNew(start)) if start.signaller_control == Some(true)
    )
}

pub fn analyse_timetable(
    timetable: &Timetable,
    map: &RailMap,
    within: ClashRanges,
) -> TimetableAnalysis {
    let location_of = |place: Option<Place<'_>>| match place? {
        Place::Name(name) => Some(name.to_owned()),
        Place::Cell(cell) => track_location(map, track_at_cell(map, cell)?).map(str::to_owned),
    };
    // why: trains meet on open track and at exits too, though none can be booked to call there.
    let name_of = |place: Option<Place<'_>>| match place? {
        Place::Name(name) => Some(name.to_owned()),
        Place::Cell(cell) => Some(
            describe_cell(map, cell)
                .name
                .unwrap_or_else(|| cell_text(cell)),
        ),
    };
    // why: RailOS leaves these out of every check, since the signaller decides where they go.
    let mut workings = workings_of(timetable);
    workings.retain(|working| !is_signaller_controlled(working));
    let platforms = count_platforms(map);
    let (arrivals, departures) = clashes::find_clashes(&workings, &name_of, &platforms, within);
    TimetableAnalysis {
        arrivals,
        departures,
        occupancy: occupancy::crowded_stretches(&workings, &location_of, &platforms),
        directions: check_directions(timetable, map),
    }
}

#[cfg(test)]
mod tests;
