//! What the map draws, as plain data. Positions are grid cells with +Y up.

use crate::{
    art::{ArtId, Rgb},
    camera::CellRange,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneCell {
    pub x: i32,
    pub y: i32,
    pub art: ArtId,
}

/// Level text, starting at the centre of its cell and centred on it vertically.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneLabel {
    pub x: i32,
    pub y: i32,
    pub text: String,
    pub point_size: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneHeadcode {
    /// Grid coordinates of the middle of the plate, which may lie between cells.
    pub x: f64,
    pub y: f64,
    pub text: String,
    /// The direction of travel on screen, in degrees clockwise from rightwards.
    pub degrees: f64,
    pub fill: Rgb,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapScene {
    /// Painted in order, so what shares a cell stacks from first to last.
    pub cells: Vec<SceneCell>,
    pub labels: Vec<SceneLabel>,
    pub headcodes: Vec<SceneHeadcode>,
}

impl MapScene {
    /// The block of cells the railway covers, which is what "fit" frames.
    pub fn bounds(&self) -> Option<CellRange> {
        CellRange::containing(self.cells.iter().map(|cell| (cell.x, cell.y)))
    }
}
