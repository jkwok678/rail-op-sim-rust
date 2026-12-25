//! What to draw over the map while it is edited, as plain data. Colours are `0xRRGGBB`.

use std::sync::Arc;

use rail_core::{
    map::{
        MapArea, PictureId, RailMap, TextId, connectivity::linked_track_report,
        pictures::PictureImage,
    },
    timetable::Cell,
    track::{
        TRACK_COLOR_BOTH, TRACK_COLOR_LENGTH, TRACK_COLOR_SPEED, Track, TrackColorState,
        track_color_state,
    },
};

use crate::{Editor, pieces::Piece, pointer::GridPoint};

// why: every two-click gesture draws from here, so a colour means the same thing in every
// tool. Standing state uses the same palette at a quieter tier, so a pick reads on top of it.
pub const START_COLOUR: u32 = 0x3b82f6;
pub const START_ERASE_COLOUR: u32 = 0xef4444;
pub const END_COLOUR: u32 = 0xf59e0b;
/// why: a shade darker than the red of an unpaired link, so hovering one that still cannot be
/// paired does not read as red on red.
pub const INVALID_COLOUR: u32 = 0xdc2626;
pub const PREVIEW_COLOUR: u32 = 0x3b82f6;
pub const PREVIEW_ERASE_COLOUR: u32 = 0xef4444;
pub const STATE_OK_COLOUR: u32 = 0x22c55e;
pub const STATE_INCOMPLETE_COLOUR: u32 = 0xef4444;

/// The way through a cell from the edge at one link to the edge at another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leg {
    pub cell: Cell,
    pub entry: u8,
    pub exit: u8,
}

/// What an overlay shows until the map changes. It walks the whole map, so keep the answer
/// while [`Editor::revision`] stays the same.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StandingMarks {
    /// A light fill and a thin outline.
    pub links: Vec<(Cell, u32)>,
    pub link_lines: Vec<(Cell, Cell)>,
    /// Preferred directions; `true` for a leg that may be run both ways.
    pub directions: Vec<(Leg, bool)>,
    /// Track whose speed or length is not the default, and the tint of its art.
    pub track_tints: Vec<(Cell, u32)>,
}

/// The paired and unpaired links.
pub fn link_marks(map: &RailMap, marks: &mut StandingMarks) {
    let report = linked_track_report(map);
    let cell = |id| map.track(id).map(cell_of);
    for pair in &report.paired_pairs {
        if let (Some(a), Some(b)) = (cell(pair.a), cell(pair.b)) {
            marks.links.push((a, STATE_OK_COLOUR));
            marks.links.push((b, STATE_OK_COLOUR));
            marks.link_lines.push((a, b));
        }
    }
    let unpaired = report.unpaired_tracks.iter().filter_map(|&id| cell(id));
    marks
        .links
        .extend(unpaired.map(|cell| (cell, STATE_INCOMPLETE_COLOUR)));
}

pub fn direction_marks(map: &RailMap, marks: &mut StandingMarks) {
    for (_, track) in map.tracks() {
        let cell = cell_of(track);
        marks
            .directions
            .extend(track.preferred_directions().iter().map(|&pair| {
                let leg = Leg {
                    cell,
                    entry: pair.entry,
                    exit: pair.exit,
                };
                (leg, track.is_direction_mirrored(pair))
            }));
    }
    // why: drawn in this order, a half cell shared with a two-way route shows that one.
    marks.directions.sort_by_key(|&(_, two_way)| two_way);
}

pub fn track_tint_marks(map: &RailMap, marks: &mut StandingMarks) {
    marks
        .track_tints
        .extend(map.tracks().filter_map(|(_, track)| {
            let colour = match track_color_state(track) {
                TrackColorState::Default => return None,
                TrackColorState::Speed => TRACK_COLOR_SPEED,
                TrackColorState::Length => TRACK_COLOR_LENGTH,
                TrackColorState::Both => TRACK_COLOR_BOTH,
            };
            Some((cell_of(track), colour))
        }));
}

pub(crate) fn cell_of(track: &Track) -> Cell {
    Cell {
        gx: track.x,
        gy: track.y,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LabelRef {
    Text(TextId),
    Picture(PictureId),
}

/// What the gesture under way shows. Cheap enough to ask for at every frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GestureMarks {
    /// Track art to tint purple, translucent so that the colours underneath stay readable.
    pub section: Vec<Cell>,
    /// A line through the centres of these cells.
    pub route_line: Vec<Cell>,
    /// A dashed line between two links that are not yet paired.
    pub link_line: Option<(Cell, Cell)>,
    pub route_legs: Vec<Leg>,
    pub route_colour: u32,
    /// A heavy outline just inside a cell.
    pub outlines: Vec<(Cell, u32)>,
    /// A dashed outline around an area.
    pub areas: Vec<(MapArea, u32)>,
    /// The original of a piece being moved, drawn fainter.
    pub dimmed: Option<MapArea>,
    /// A piece about to be placed.
    pub ghost: Option<(Piece, Cell)>,
    pub picture_ghost: Option<(Arc<PictureImage>, GridPoint)>,
    /// A label being dragged, and where to draw it until it is let go.
    pub moved: Option<(LabelRef, GridPoint)>,
}

impl Editor {
    /// The overlays that are switched on or that the tool in use needs.
    pub fn standing_marks(&self) -> StandingMarks {
        let mut marks = StandingMarks::default();
        if self.shows_links() {
            link_marks(self.map(), &mut marks);
        }
        if self.shows_directions() {
            direction_marks(self.map(), &mut marks);
        }
        // why: a heatmap takes the place of the tints.
        if self.section.tinted && self.heatmap.is_none() {
            track_tint_marks(self.map(), &mut marks);
        }
        marks
    }

    pub fn gesture_marks(&self) -> GestureMarks {
        let mut marks = GestureMarks {
            route_colour: PREVIEW_COLOUR,
            ..GestureMarks::default()
        };
        self.select_marks(&mut marks);
        self.add_marks(&mut marks);
        self.link_tool_marks(&mut marks);
        self.section_marks(&mut marks);
        self.direction_tool_marks(&mut marks);
        self.text_marks(&mut marks);
        marks
    }
}

#[cfg(test)]
pub(crate) mod tests;
