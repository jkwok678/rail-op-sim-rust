//! Where the pointer is on the map, and how a press ended.

use rail_core::{map::TextId, timetable::Cell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
}

/// A place on the map in cells, +Y up, with a cell's centre on its whole coordinate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridPoint {
    pub x: f64,
    pub y: f64,
}

/// why: the window has already resolved the camera, so a tool never has to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointer {
    pub button: Button,
    pub cell: Cell,
    /// why: unsnapped, which placing a label needs.
    pub at: GridPoint,
    /// The label drawn under the pointer.
    ///
    /// why: how wide a label is depends on its font, which only the window can measure.
    pub text: Option<TextId>,
    /// why: tells a click that wobbled from a drag, in points and so the same at every zoom.
    pub dragged: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// The press became a pan, or its release was never seen.
    Cancelled,
    /// The pointer went further than a hand trembles.
    Drag,
    Click,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Crosshair,
    Pointer,
    Text,
    Move,
}
