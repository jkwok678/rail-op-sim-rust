//! Colours that show how fast or how long each piece of track is.

use rail_core::{
    js,
    map::RailMap,
    timetable::Cell,
    track::{Rail, Track, opposite_link},
};

/// why: RailOS's own colours: red, orange, yellow, green, cyan, blue and violet.
const COLOURS: [[u8; 3]; 7] = [
    [255, 0, 0],
    [255, 127, 0],
    [255, 255, 0],
    [0, 255, 0],
    [0, 255, 255],
    [0, 0, 255],
    [127, 0, 255],
];

const LAST: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeatmapKind {
    Speed,
    Length,
}

impl HeatmapKind {
    pub const ALL: [Self; 2] = [Self::Speed, Self::Length];

    /// why: RailOS fixes these ends, km/h and metres, so a colour means the same on every railway.
    fn range(self) -> (f64, f64) {
        match self {
            Self::Speed => (10.0, 400.0),
            Self::Length => (10.0, 3000.0),
        }
    }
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
pub fn heatmap_colour(kind: HeatmapKind, value: f64, red_high: bool) -> u32 {
    let position = position_of(kind, value);
    colour_at(if red_high { 1.0 - position } else { position })
}

fn position_of(kind: HeatmapKind, value: f64) -> f64 {
    let (low, high) = kind.range();
    libm::log(value.max(low).min(high) / low) / libm::log(high / low)
}

fn colour_at(position: f64) -> u32 {
    let scaled = position * LAST;
    let index = scaled.floor();
    let mut rest = COLOURS.iter().skip(index as usize);
    let Some(&from) = rest.next() else { return 0 };
    let to = rest.next().copied().unwrap_or(from);
    let t = scaled - index;
    from.into_iter().zip(to).fold(0, |colour, (a, b)| {
        let (a, b) = (f64::from(a), f64::from(b));
        // why: RailOS stores each channel in an int, which drops the fraction.
        (colour << 8) | (a + (b - a) * t) as u32
    })
}

/// why: one stop for each colour, so a gradient drawn between them is the scale itself.
pub fn heatmap_key(kind: HeatmapKind, red_high: bool) -> Vec<HeatmapStop> {
    let (low, high) = kind.range();
    (0..COLOURS.len())
        .map(|i| {
            let value = js::round(low * libm::pow(high / low, i as f64 / LAST));
            HeatmapStop {
                value,
                position: position_of(kind, value),
                colour: heatmap_colour(kind, value, red_high),
            }
        })
        .collect()
}

/// Every rail of the railway, those that pass under another first.
pub fn heat_rails(map: &RailMap, kind: HeatmapKind, red_high: bool) -> Vec<HeatRail> {
    let mut lower = Vec::new();
    let mut upper = Vec::new();
    for (_, track) in map.tracks() {
        let cell = Cell {
            gx: track.x,
            gy: track.y,
        };
        for rail in rails_of(track) {
            let drawn = HeatRail {
                cell,
                entry: rail.a,
                exit: rail.b,
                colour: heatmap_colour(kind, rail_value(track, kind, rail.secondary), red_high),
            };
            if is_lower_rail(track, rail) {
                lower.push(drawn);
            } else {
                upper.push(drawn);
            }
        }
    }
    lower.append(&mut upper);
    lower
}

/// why: a buffer, exit or link has one link and so no rail, but its art runs across the whole cell.
fn rails_of(track: &Track) -> Vec<Rail> {
    let rails = track.subtype().rails();
    match track.subtype().links().first() {
        Some(&only) if rails.is_empty() => vec![Rail {
            a: only,
            b: opposite_link(only),
            secondary: false,
        }],
        _ => rails,
    }
}

fn rail_value(track: &Track, kind: HeatmapKind, secondary: bool) -> f64 {
    match (kind, secondary) {
        (HeatmapKind::Speed, false) => track.main_speed,
        (HeatmapKind::Speed, true) => track.secondary_speed(),
        (HeatmapKind::Length, false) => track.main_length,
        (HeatmapKind::Length, true) => track.secondary_length(),
    }
}

/// why: a flyover's lower rail passes under the other, and a switch's shared part shows its main rail.
fn is_lower_rail(track: &Track, rail: Rail) -> bool {
    track
        .subtype()
        .flyover_top_links()
        .map_or(rail.secondary, |top| !top.contains(&rail.a))
}

#[cfg(test)]
mod tests;
