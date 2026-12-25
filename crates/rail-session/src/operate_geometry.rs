//! Where routes and trains lie, in world pixels, and what colour a train is.

use std::f64::consts::{FRAC_PI_2, PI};

use rail_core::map::connectivity::link_offset;
use rail_core::track::SignalAspect;
use rail_sim::types::{TrainStatus, WaitReason};
use rail_sim::view_types::{TrainView, ViewSeg};

use crate::operate_text::shows_failure;

/// World pixels between adjacent cell centres.
pub const CELL_SIZE: f64 = 32.0;

/// why: a segment runs from the middle of its entry edge through the cell centre
/// to the middle of its exit edge, and a fraction is measured the same way.
/// +Y is down, unlike the grid's.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub const fn point(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn centre(gx: i32, gy: i32) -> Point {
    point(f64::from(gx) * CELL_SIZE, -f64::from(gy) * CELL_SIZE)
}

pub fn edge_point(gx: i32, gy: i32, link: u8) -> Point {
    let centre = centre(gx, gy);
    let (dx, dy) = link_offset(link).unwrap_or_default();
    // why: grid +Y is up and world +Y is down.
    point(
        centre.x + f64::from(dx) * CELL_SIZE / 2.0,
        centre.y - f64::from(dy) * CELL_SIZE / 2.0,
    )
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    point(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn dist(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn same_point(a: Point, b: Point) -> bool {
    dist(a, b) < 1e-6
}

/// why: eight samples is enough for a tight curve to read as a smooth band.
const CURVE_STEPS: u8 = 8;

const LINK_UP: u8 = 1;
const LINK_LEFT: u8 = 3;
const LINK_RIGHT: u8 = 5;
const LINK_DOWN: u8 = 7;

fn is_vertical_link(link: u8) -> bool {
    link == LINK_UP || link == LINK_DOWN
}

fn is_cardinal_link(link: u8) -> bool {
    is_vertical_link(link) || link == LINK_LEFT || link == LINK_RIGHT
}

fn is_quarter_turn(entry: u8, exit: u8) -> bool {
    is_cardinal_link(entry)
        && is_cardinal_link(exit)
        && is_vertical_link(entry) != is_vertical_link(exit)
}

/// why: a quarter turn cuts the corner, with the cell centre as the curve's
/// control point; other rails pass through the middle.
pub fn seg_path(seg: &ViewSeg) -> Vec<Point> {
    let entry = edge_point(seg.gx, seg.gy, seg.entry);
    let centre = centre(seg.gx, seg.gy);
    let exit = edge_point(seg.gx, seg.gy, seg.exit);
    if !is_quarter_turn(seg.entry, seg.exit) {
        return vec![entry, centre, exit];
    }
    (0..=CURVE_STEPS)
        .map(|i| {
            let t = f64::from(i) / f64::from(CURVE_STEPS);
            lerp(lerp(entry, centre, t), lerp(centre, exit, t), t)
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Station {
    point: Point,
    at: f64,
}

fn measure(points: &[Point]) -> Vec<Station> {
    let mut at = 0.0;
    let mut previous: Option<Point> = None;
    points
        .iter()
        .map(|&point| {
            if let Some(previous) = previous {
                at += dist(previous, point);
            }
            previous = Some(point);
            Station { point, at }
        })
        .collect()
}

fn length_of(stations: &[Station]) -> f64 {
    stations.last().map_or(0.0, |s| s.at)
}

/// The origin for an empty line, which no caller has.
fn at_distance(stations: &[Station], d: f64) -> Point {
    let Some((first, rest)) = stations.split_first() else {
        return Point::default();
    };
    let mut previous = *first;
    for (i, s) in rest.iter().enumerate() {
        if d <= s.at || i + 1 == rest.len() {
            let span = s.at - previous.at;
            let t = if span > 0.0 {
                (d - previous.at) / span
            } else {
                0.0
            };
            return lerp(previous.point, s.point, t.clamp(0.0, 1.0));
        }
        previous = *s;
    }
    first.point
}

fn inner_points(stations: &[Station], start: f64, end: f64) -> impl Iterator<Item = Point> {
    let inner = stations
        .get(1..stations.len().saturating_sub(1))
        .unwrap_or_default();
    inner
        .iter()
        .filter(move |s| s.at > start + 1e-6 && s.at < end - 1e-6)
        .map(|s| s.point)
}

/// why: `t` is a fraction of the rail length, 0 at the entry edge and 1 at the exit.
pub fn point_along(seg: &ViewSeg, t: f64) -> Point {
    let stations = measure(&seg_path(seg));
    at_distance(&stations, t * length_of(&stations))
}

pub fn span_points(seg: &ViewSeg) -> Vec<Point> {
    let stations = measure(&seg_path(seg));
    let total = length_of(&stations);
    let start = seg.from * total;
    let end = seg.to * total;
    let mut points = vec![at_distance(&stations, start)];
    points.extend(inner_points(&stations, start, end));
    points.push(at_distance(&stations, end));
    points
}

/// The last `d` of a line.
pub fn path_tail(points: &[Point], d: f64) -> Vec<Point> {
    let stations = measure(points);
    let total = length_of(&stations);
    let Some(&end) = points.last().filter(|_| points.len() >= 2 && d < total) else {
        return points.to_vec();
    };
    let start = total - d;
    let mut tail = vec![at_distance(&stations, start)];
    tail.extend(inner_points(&stations, start, f64::INFINITY));
    tail.push(end);
    tail
}

fn longest_piece(paths: &[Vec<Point>]) -> Vec<Station> {
    let mut best: Vec<Station> = Vec::new();
    for points in paths {
        if points.len() < 2 {
            continue;
        }
        let stations = measure(points);
        if best.is_empty() || length_of(&stations) > length_of(&best) {
            best = stations;
        }
    }
    best
}

/// why: the longest piece only, as the headcode uses, since a train mid-hop has its other piece elsewhere on the map.
pub fn top_left(paths: &[Vec<Point>]) -> Option<Point> {
    longest_piece(paths)
        .iter()
        .map(|s| s.point)
        .reduce(|a, b| point(a.x.min(b.x), a.y.min(b.y)))
}

/// Where a headcode goes, and the angle it is turned to, clockwise in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
}

pub fn label_anchor(paths: &[Vec<Point>]) -> Option<Anchor> {
    let best = longest_piece(paths);
    let (&first, rest) = best.split_first()?;
    let mid = length_of(&best) / 2.0;
    let mut a = first;
    let mut b = first;
    for (i, &s) in rest.iter().enumerate() {
        b = s;
        if s.at >= mid || i + 1 == rest.len() {
            break;
        }
        a = s;
    }
    let mut angle = (b.point.y - a.point.y).atan2(b.point.x - a.point.x);
    // why: keep the headcode in the right-side-up half-turn.
    if angle > FRAC_PI_2 {
        angle -= PI;
    } else if angle <= -FRAC_PI_2 {
        angle += PI;
    }
    let at = at_distance(&best, mid);
    Some(Anchor {
        x: at.x,
        y: at.y,
        angle,
    })
}

pub fn train_paths(train: &TrainView) -> Vec<Vec<Point>> {
    joined_paths(&train.segs)
}

/// why: segments that meet are one stroke so caps do not overlap, and a
/// linked-track hop starts a new piece so nothing is drawn across the map.
pub fn joined_paths(segs: &[ViewSeg]) -> Vec<Vec<Point>> {
    let mut paths = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    for seg in segs {
        let span = span_points(seg);
        if let (Some(&last), Some(&head)) = (current.last(), span.first())
            && !same_point(last, head)
        {
            paths.push(std::mem::take(&mut current));
        }
        for p in span {
            if current.last().is_none_or(|&prev| !same_point(prev, p)) {
                current.push(p);
            }
        }
    }
    if !current.is_empty() {
        paths.push(current);
    }
    paths
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    Red,
    Yellow,
    DoubleYellow,
    Green,
    White,
}

const LAMP_RED: i32 = 0;
const LAMP_YELLOW: i32 = 1;
const LAMP_DOUBLE_YELLOW: i32 = 2;

/// why: a two-aspect signal jumps to green, a three-aspect one has no double
/// yellow, and a shunt shows white for proceed.
pub fn signal_lamp(aspect: i32, capability: i32) -> Lamp {
    if aspect <= LAMP_RED {
        Lamp::Red
    } else if capability == SignalAspect::Shunt.value() {
        Lamp::White
    } else if capability == SignalAspect::TwoAspect.value() {
        Lamp::Green
    } else if aspect == LAMP_YELLOW {
        Lamp::Yellow
    } else if aspect == LAMP_DOUBLE_YELLOW && capability >= SignalAspect::FourAspect.value() {
        Lamp::DoubleYellow
    } else {
        Lamp::Green
    }
}

const CALL_ON_COLOR: u32 = 0xff33ff;
const FAILED_COLOR: u32 = 0xff6600;

/// A train's body as `0xRRGGBB`.
pub fn train_color(train: &TrainView) -> u32 {
    if train.calling_on_allowed {
        return CALL_ON_COLOR;
    }
    if shows_failure(train) {
        return FAILED_COLOR;
    }
    // why: these match RailOS headcode backgrounds.
    match train.status {
        TrainStatus::Running => 0xcbd5e1,
        TrainStatus::Dwelling => 0x86efac,
        TrainStatus::Spad => 0xfde047,
        TrainStatus::Crashed | TrainStatus::Derailed => 0xdc2626,
        TrainStatus::Finished => 0x94a3b8,
        TrainStatus::Waiting => match train.wait.unwrap_or(WaitReason::Station) {
            WaitReason::Signal => 0x66ff00,
            WaitReason::Train => 0x9999ff,
            WaitReason::Buffers => 0x67e8f9,
            WaitReason::Station => 0x86efac,
            WaitReason::Signaller => 0xfbbf24,
            WaitReason::Power => 0xfb923c,
        },
    }
}

#[cfg(test)]
mod tests;
