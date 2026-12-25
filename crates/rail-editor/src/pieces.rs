//! The pieces of the palette, and putting one on the map.

use rail_core::{
    enums::{ParapetType, Platform},
    map::{MapArea, RailMap},
    track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind},
};

/// A heading of the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PieceKind {
    Track(TrackKind),
    NamedLocation,
    Concourse,
    Parapet,
    Platform,
    LevelCrossing,
}

/// One piece to place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// why: the aspect is read only for a signal.
    Track(Subtype, SignalAspect),
    NamedLocation,
    Concourse,
    Parapet(ParapetType),
    Platform(Platform),
    LevelCrossing,
}

impl Piece {
    pub fn kind(self) -> PieceKind {
        match self {
            Self::Track(subtype, _) => PieceKind::Track(subtype.kind()),
            Self::NamedLocation => PieceKind::NamedLocation,
            Self::Concourse => PieceKind::Concourse,
            Self::Parapet(_) => PieceKind::Parapet,
            Self::Platform(_) => PieceKind::Platform,
            Self::LevelCrossing => PieceKind::LevelCrossing,
        }
    }

    /// What the undo button calls placing it.
    pub fn undo_label(self) -> String {
        match self {
            Self::Track(subtype, _) => format!("Add {}", subtype.kind().phrase()),
            Self::NamedLocation => "Add named location".to_owned(),
            Self::Concourse => "Add concourse".to_owned(),
            Self::Parapet(_) => "Add parapet".to_owned(),
            Self::Platform(_) => "Add platform".to_owned(),
            Self::LevelCrossing => "Add level crossing".to_owned(),
        }
    }
}

/// Puts a piece on a cell. A cell that cannot take it is left as it is.
pub fn place(map: &mut RailMap, piece: Piece, x: i32, y: i32) {
    // why: a new element between two different names stays unnamed, so what the core offers is not used.
    match piece {
        Piece::Track(subtype, aspect) => {
            let options = TrackDataOptions {
                aspect: aspect.value(),
                ..TrackDataOptions::default()
            };
            // why: a taken cell is a no-op rather than a failure.
            map.add_track(TrackData::with_options(subtype, options), x, y)
                .ok();
        }
        Piece::NamedLocation => {
            map.create_add_named_location(x, y);
        }
        Piece::Concourse => {
            map.create_add_concourse(x, y);
        }
        Piece::Parapet(parapet_type) => {
            map.add_parapet(parapet_type, x, y);
        }
        Piece::Platform(side) => {
            map.add_platform(side, x, y);
        }
        Piece::LevelCrossing => map.add_level_crossing(x, y),
    }
}

fn has_room_for(map: &RailMap, piece: Piece, x: i32, y: i32) -> bool {
    match piece {
        Piece::NamedLocation => map.can_add_named_location(x, y),
        Piece::Platform(side) => map.can_add_platform(side, x, y),
        // why: as in RailOS, an area is never filled with crossings.
        Piece::LevelCrossing => false,
        Piece::Track(..) | Piece::Concourse | Piece::Parapet(_) => !map.has_element_at(x, y),
    }
}

/// Fills the free cells of an area, and returns how many were filled.
pub fn fill_area(map: &mut RailMap, area: MapArea, piece: Piece) -> usize {
    // why: checking every preferred direction after each new track makes a large area far too slow.
    map.deferring_revalidation(|map| {
        let mut placed = 0;
        for x in area.left..=area.right {
            for y in area.bottom..=area.top {
                // why: asks first, because placing on an occupied cell can still give the piece there a neighbour's name.
                if has_room_for(map, piece, x, y) {
                    place(map, piece, x, y);
                    placed += 1;
                }
            }
        }
        placed
    })
}

#[cfg(test)]
mod tests;
