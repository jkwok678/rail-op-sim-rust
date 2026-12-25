//! Edits to every piece in a block of cells.

use super::pictures::InvalidPictureError;
use super::{RailMap, SerializedMap};
use crate::track::Turn;

/// why: whole cells with every edge included, so an area of one cell has equal edges. +Y is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapArea {
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
    pub top: i32,
}

/// why: plain data that shares only images with a map, so it outlives edits and can be sent as JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct MapPiece {
    pub width: i32,
    pub height: i32,
    /// why: a whole saved map, so the loader takes it as it is; positions count from the bottom left cell.
    pub contents: SerializedMap,
}

/// What to set on every piece of track in an area; `None` leaves a value alone.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AreaValues {
    pub speed: Option<f64>,
    pub length: Option<f64>,
}

impl MapArea {
    pub fn between(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        Self {
            left: x1.min(x2),
            bottom: y1.min(y2),
            right: x1.max(x2),
            top: y1.max(y2),
        }
    }

    /// why: a label lies between cells, and counts as in the one it is drawn in.
    pub fn contains(&self, _x: f64, _y: f64) -> bool {
        unreachable!("not written yet")
    }
}

pub fn delete_top_element(_map: &mut RailMap, _x: i32, _y: i32) -> bool {
    unreachable!("not written yet")
}

pub fn delete_cell(_map: &mut RailMap, _x: i32, _y: i32) -> bool {
    unreachable!("not written yet")
}

pub fn delete_area(_map: &mut RailMap, _area: MapArea) {
    unreachable!("not written yet")
}

pub fn set_area_values(_map: &mut RailMap, _area: MapArea, _values: AreaValues) {
    unreachable!("not written yet")
}

pub fn allow_both_directions(_map: &mut RailMap, _area: MapArea) {
    unreachable!("not written yet")
}

pub fn copy_area(_map: &RailMap, _area: MapArea, _names: bool) -> MapPiece {
    unreachable!("not written yet")
}

pub fn area_of_piece(_piece: &MapPiece, _at: (i32, i32)) -> MapArea {
    unreachable!("not written yet")
}

pub fn place_piece(
    _map: &mut RailMap,
    _piece: &MapPiece,
    _at: (i32, i32),
) -> Result<(), InvalidPictureError> {
    unreachable!("not written yet")
}

pub fn turn_point(_point: (i32, i32), _size: (i32, i32), _turn: Turn) -> (i32, i32) {
    unreachable!("not written yet")
}

pub fn turn_piece(_piece: &MapPiece, _turn: Turn) -> MapPiece {
    unreachable!("not written yet")
}

pub fn move_area(
    _map: &mut RailMap,
    _from: MapArea,
    _to: (i32, i32),
    _piece: &MapPiece,
) -> Result<(), InvalidPictureError> {
    unreachable!("not written yet")
}

/// How many pieces lie in the area, not counting those also in `except`.
pub fn count_pieces(_map: &RailMap, _area: MapArea, _except: Option<MapArea>) -> usize {
    unreachable!("not written yet")
}
