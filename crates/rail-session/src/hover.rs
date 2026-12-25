//! Which tooltips show for the cell under the pointer.

use indexmap::IndexMap;
use rail_core::map::RailMap;
use rail_core::track::TrackKind;
use rail_sim::types::{TrainId, TrainTimetableRow};
use rail_sim::view_types::SimView;

use crate::exit_info::{NextTrain, next_train_in};
use crate::failure_text::failure_text;
use crate::track_info::{TrackInfo, build_track_info};
use crate::train_info::{HoveredTrainInfo, TrainInfoOptions, find_train_at, hovered_train_info};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoverSwitches {
    pub track_info: bool,
    pub train_info: bool,
    pub train_timetable: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hover {
    /// why: shown above the pointer, so it can sit beside any of the others.
    pub failure: Option<String>,
    pub train: Option<HoveredTrainInfo>,
    /// Over an exit; the inner `None` is "no more trains due".
    pub exit: Option<Option<NextTrain>>,
    pub track: Option<TrackInfo>,
}

pub fn hover_at(
    map: &RailMap,
    view: Option<&SimView>,
    timetables: &IndexMap<TrainId, Vec<TrainTimetableRow>>,
    switches: HoverSwitches,
    gx: i32,
    gy: i32,
) -> Hover {
    // why: shown whatever the tooltip settings say, as nothing else tells the player when the track will be back.
    let failure = view
        .and_then(|view| view.failures.iter().find(|f| f.gx == gx && f.gy == gy))
        .map(|f| failure_text(f.kind, f.repair));
    let want_train = switches.train_info || switches.train_timetable;
    let train = view
        .filter(|_| want_train)
        .and_then(|view| find_train_at(&view.trains, gx, gy))
        .map(|train| {
            hovered_train_info(
                train,
                TrainInfoOptions {
                    timetable_rows: timetables.get(&train.id).map_or(&[], Vec::as_slice),
                    show_basic: switches.train_info,
                    show_timetable: switches.train_timetable,
                },
            )
        });
    let track = map.track_at(gx, gy);
    // why: the exit tooltip takes the spot the track tooltip would, as a train's does.
    let exit = view
        .filter(|_| switches.train_info && train.is_none())
        .filter(|_| track.is_some_and(|t| t.kind() == TrackKind::Exit))
        .map(|view| next_train_in(view, gx, gy));
    let track = track
        .filter(|_| switches.track_info && train.is_none() && exit.is_none())
        .map(build_track_info);
    Hover {
        failure,
        train,
        exit,
        track,
    }
}

#[cfg(test)]
mod tests;
