use rail_core::{
    enums::{ParapetType, Platform},
    map::RailMap,
    track::TrackKind,
};

use super::{Piece, PieceKind, place};
use crate::editor::tests::piece;

#[test]
fn names_the_step_and_the_page_of_each_piece() {
    for (piece, label, kind) in [
        (
            piece(TrackKind::Buffer, "BUFFERLEFT"),
            "Add buffer",
            PieceKind::Track(TrackKind::Buffer),
        ),
        (
            Piece::NamedLocation,
            "Add named location",
            PieceKind::NamedLocation,
        ),
        (Piece::Concourse, "Add concourse", PieceKind::Concourse),
        (
            Piece::Parapet(ParapetType::Parapet1),
            "Add parapet",
            PieceKind::Parapet,
        ),
        (
            Piece::Platform(Platform::Up),
            "Add platform",
            PieceKind::Platform,
        ),
        (
            Piece::LevelCrossing,
            "Add level crossing",
            PieceKind::LevelCrossing,
        ),
    ] {
        assert_eq!(piece.undo_label(), label);
        assert_eq!(piece.kind(), kind);
    }
}

#[test]
fn a_cell_that_cannot_take_a_piece_is_left_as_it_is() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    place(&mut map, Piece::Concourse, 0, 0);
    let before = map.to_serialized();
    for piece in [
        piece(TrackKind::Straight, "STRAIGHTH"),
        Piece::Concourse,
        Piece::NamedLocation,
        Piece::Parapet(ParapetType::Parapet1),
        Piece::Platform(Platform::Up),
        Piece::LevelCrossing,
    ] {
        place(&mut map, piece, 0, 0);
    }
    assert_eq!(map.to_serialized(), before);
}
