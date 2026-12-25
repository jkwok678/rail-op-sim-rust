//! Colours that show how fast or how long each piece of track is.

use rail_core::{map::RailMap, timetable::Cell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeatmapKind {
    Speed,
    Length,
}

/// One rail to draw over, from the edge at link `entry` to the one at `exit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeatRail {
    pub cell: Cell,
    pub entry: u8,
    pub exit: u8,
    /// `0xRRGGBB`.
    pub colour: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeatmapStop {
    pub value: f64,
    /// 0 at the low end and 1 at the high end.
    pub position: f64,
    pub colour: u32,
}

/// Red is the low end unless `red_high` swaps the ends.
pub fn heatmap_colour(_kind: HeatmapKind, _value: f64, _red_high: bool) -> u32 {
    unreachable!("not written yet")
}

/// why: one stop for each colour, so a gradient drawn between them is the scale itself.
pub fn heatmap_key(_kind: HeatmapKind, _red_high: bool) -> Vec<HeatmapStop> {
    unreachable!("not written yet")
}

/// Every rail of the railway, those that pass under another first.
pub fn heat_rails(_map: &RailMap, _kind: HeatmapKind, _red_high: bool) -> Vec<HeatRail> {
    unreachable!("not written yet")
}
