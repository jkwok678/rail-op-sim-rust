//! The pieces of the palette, and putting one on the map.

use rail_core::{
    enums::{ParapetType, Platform},
    map::{MapArea, RailMap},
    track::{SignalAspect, Subtype, TrackKind},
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
        unreachable!("not written yet")
    }
}

/// Puts a piece on a cell. A cell that cannot take it is left as it is.
pub fn place(_map: &mut RailMap, _piece: Piece, _x: i32, _y: i32) {
    unreachable!("not written yet")
}

/// Fills the free cells of an area, and returns how many were filled.
pub fn fill_area(_map: &mut RailMap, _area: MapArea, _piece: Piece) -> usize {
    unreachable!("not written yet")
}
