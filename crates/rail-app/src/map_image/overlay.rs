//! What lies over the railway: preferred directions, or routes, failures and trains.

use rail_core::map::RailMap;
use rail_editor::marks::{Leg, StandingMarks, direction_marks};
use rail_session::operate_geometry::{
    Point, edge_point, joined_paths, label_anchor, path_tail, top_left, train_color, train_paths,
};
use rail_sim::{
    types::RouteKind,
    view_types::{SimView, TrainView},
};
use resvg::tiny_skia::{LineCap, LineJoin, Path, PathBuilder, Rect};

use super::{Item, Shape, colour, line, rect, stroke};
use crate::{camera::CELL_SIZE, headcode};

// why: the colours and sizes of the map on screen.
const LEG_ONE_WAY: u32 = 0x22c55e;
const LEG_BOTH_WAYS: u32 = 0xa855f7;
const ARROW_ONE_WAY: u32 = 0x166534;
const ARROW_BOTH_WAYS: u32 = 0x6b21a8;
const LEG_WIDTH: f64 = CELL_SIZE * 0.16;
const ARROW_OFFSET: f64 = CELL_SIZE * 0.32;
const ARROW_SIZE: f64 = CELL_SIZE * 0.16;

const ROUTE_ALPHA: f32 = 0.55;
const ROUTE_WIDTH: f64 = CELL_SIZE * 0.3;
const LOCK_COLOUR: u32 = 0x7c3aed;
const LOCK_CROSSES: [(u32, f64); 2] = [(0xffffff, CELL_SIZE * 0.14), (0x1e1b4b, CELL_SIZE * 0.07)];
const LOCK_CROSS_HALF: f64 = CELL_SIZE * 0.2;
const FAILURE_COLOUR: u32 = 0x000000;
const FAILURE_WIDTH: f64 = CELL_SIZE * 0.1;
const FAILURE_CORNER: f64 = CELL_SIZE * 0.25;
const BODY_WIDTH: f64 = headcode::PLATE_HEIGHT;
const FRONT_COLOUR: u32 = 0xdc2626;
const CONTROL_COLOUR: u32 = 0xd97706;
const CONTROL_WIDTH: f64 = 2.0;
const REMINDER_COLOUR: u32 = 0x0284c7;
const REMINDER_RADIUS: f64 = 3.0;
/// why: how far a long reference's light outline reaches past its letters.
const OUTLINE_REACH: f64 = 2.0;

fn route_colour(kind: RouteKind) -> u32 {
    match kind {
        RouteKind::Auto => 0x0ea5e9,
        RouteKind::Preferred => 0x10b981,
        RouteKind::Unrestricted => 0xef4444,
    }
}

fn centre(gx: i32, gy: i32) -> Point {
    Point {
        x: f64::from(gx) * CELL_SIZE,
        y: -f64::from(gy) * CELL_SIZE,
    }
}

fn through(points: &[Point], close: bool) -> Option<Path> {
    line(points.iter().map(|p| (p.x, p.y)), close)
}

/// A path's box, grown by how far its stroke reaches past it.
fn around(path: &Path, reach: f64) -> Option<Rect> {
    let b = path.bounds();
    let reach = reach as f32;
    Rect::from_ltrb(
        b.left() - reach,
        b.top() - reach,
        b.right() + reach,
        b.bottom() + reach,
    )
}

fn stroked(
    path: Option<Path>,
    ink: u32,
    alpha: f32,
    width: f64,
    (cap, join): (LineCap, LineJoin),
    items: &mut Vec<Item>,
) -> Option<Rect> {
    let path = path?;
    let bounds = around(&path, width)?;
    items.push(Item {
        bounds,
        shape: Shape::Stroke(path, colour(ink, alpha), stroke(width, cap, join)),
    });
    Some(bounds)
}

fn filled(path: Option<Path>, ink: u32, items: &mut Vec<Item>) -> Option<Rect> {
    let path = path?;
    let bounds = path.bounds();
    items.push(Item {
        bounds,
        shape: Shape::Fill(path, colour(ink, 1.0)),
    });
    Some(bounds)
}

const BAND: (LineCap, LineJoin) = (LineCap::Butt, LineJoin::Round);
const BODY: (LineCap, LineJoin) = (LineCap::Butt, LineJoin::Miter);
const ROUND: (LineCap, LineJoin) = (LineCap::Round, LineJoin::Round);

/// The corners of the arrow on a leg, which points from its entry toward its exit.
fn arrow(leg: Leg) -> [Point; 3] {
    let middle = centre(leg.cell.gx, leg.cell.gy);
    let toward = |link: u8| {
        let edge = edge_point(leg.cell.gx, leg.cell.gy, link);
        let (x, y) = (edge.x - middle.x, edge.y - middle.y);
        let length = x.hypot(y);
        if length == 0.0 {
            (0.0, 0.0)
        } else {
            (x / length, y / length)
        }
    };
    let (entry, exit) = (toward(leg.entry), toward(leg.exit));
    let (mut x, mut y) = (exit.0 - entry.0, exit.1 - entry.1);
    let length = x.hypot(y);
    if length > 0.0 {
        (x, y) = (x / length, y / length);
    }
    let base = Point {
        x: middle.x + entry.0 * ARROW_OFFSET,
        y: middle.y + entry.1 * ARROW_OFFSET,
    };
    let corner = |along: f64, across: f64| Point {
        x: base.x + (x * along - y * across) * ARROW_SIZE,
        y: base.y + (y * along + x * across) * ARROW_SIZE,
    };
    [corner(1.0, 0.0), corner(-0.5, 0.7), corner(-0.5, -0.7)]
}

pub(super) fn directions(map: &RailMap, items: &mut Vec<Item>) {
    let mut marks = StandingMarks::default();
    direction_marks(map, &mut marks);
    // why: one-way, then two-way, so a shared half-cell reads purple.
    for (both, ink) in [(false, LEG_ONE_WAY), (true, LEG_BOTH_WAYS)] {
        for &(leg, _) in marks.directions.iter().filter(|(_, two)| *two == both) {
            let path = [
                edge_point(leg.cell.gx, leg.cell.gy, leg.entry),
                centre(leg.cell.gx, leg.cell.gy),
                edge_point(leg.cell.gx, leg.cell.gy, leg.exit),
            ];
            stroked(through(&path, false), ink, 1.0, LEG_WIDTH, ROUND, items);
        }
    }
    for (both, ink) in [(false, ARROW_ONE_WAY), (true, ARROW_BOTH_WAYS)] {
        for &(leg, _) in marks.directions.iter().filter(|(_, two)| *two == both) {
            filled(through(&arrow(leg), true), ink, items);
        }
    }
}

/// Routes, locks, failures and trains. Says where each train and its lettering
/// reach, as those can pass the railway's edge. A route still being set is left
/// out, as RailOS does.
pub(super) fn operating(view: &SimView, long_refs: bool, items: &mut Vec<Item>) -> Vec<Rect> {
    for route in &view.routes {
        for piece in joined_paths(&route.segs) {
            let ink = route_colour(route.kind);
            stroked(
                through(&piece, false),
                ink,
                ROUTE_ALPHA,
                ROUTE_WIDTH,
                BAND,
                items,
            );
        }
    }
    for lock in &view.locked_routes {
        for piece in joined_paths(&lock.segs) {
            let path = through(&piece, false);
            stroked(path, LOCK_COLOUR, ROUTE_ALPHA, ROUTE_WIDTH, BAND, items);
        }
        for (ink, width) in LOCK_CROSSES {
            for seg in &lock.segs {
                let Point { x, y } = centre(seg.gx, seg.gy);
                let h = LOCK_CROSS_HALF;
                for (from, to) in [((-h, -h), (h, h)), ((-h, h), (h, -h))] {
                    let path = line([(x + from.0, y + from.1), (x + to.0, y + to.1)], false);
                    stroked(path, ink, 1.0, width, ROUND, items);
                }
            }
        }
    }
    for failure in &view.failures {
        let Point { x, y } = centre(failure.gx, failure.gy);
        // why: the outline lies just inside the cell.
        let half = CELL_SIZE / 2.0 - FAILURE_WIDTH / 2.0;
        let path = rounded(x, y, half, FAILURE_CORNER - FAILURE_WIDTH / 2.0);
        stroked(path, FAILURE_COLOUR, 1.0, FAILURE_WIDTH, BAND, items);
    }
    trains(view, long_refs, items)
}

/// A square about a point with its corners rounded.
fn rounded(x: f64, y: f64, half: f64, radius: f64) -> Option<Path> {
    let at = |dx: f64, dy: f64| ((x + dx) as f32, (y + dy) as f32);
    let (side, start) = (half, half - radius);
    let mut path = PathBuilder::new();
    let (px, py) = at(-start, -side);
    path.move_to(px, py);
    for (edge, corner, end) in [
        ((start, -side), (side, -side), (side, -start)),
        ((side, start), (side, side), (start, side)),
        ((-start, side), (-side, side), (-side, start)),
        ((-side, -start), (-side, -side), (-start, -side)),
    ] {
        let (ex, ey) = at(edge.0, edge.1);
        path.line_to(ex, ey);
        let ((cx, cy), (tx, ty)) = (at(corner.0, corner.1), at(end.0, end.1));
        path.quad_to(cx, cy, tx, ty);
    }
    path.close();
    path.finish()
}

fn trains(view: &SimView, long_refs: bool, items: &mut Vec<Item>) -> Vec<Rect> {
    let drawn: Vec<(&TrainView, Vec<Vec<Point>>)> = view
        .trains
        .iter()
        .map(|train| {
            // why: a train mid-hop is two pieces, so nothing is drawn across the map between them.
            let mut pieces = train_paths(train);
            pieces.retain(|points| points.len() >= 2);
            (train, pieces)
        })
        .collect();
    let mut reach = Vec::new();
    for (train, pieces) in &drawn {
        let Some(anchor) = label_anchor(pieces) else {
            continue;
        };
        let ink = train_color(train);
        for piece in pieces {
            let path = through(piece, false);
            reach.extend(stroked(path, ink, 1.0, BODY_WIDTH, BODY, items));
        }
        // why: the plate is the body colour so the headcode stays readable on a short train.
        let half = plate_length(&train.headcode) / 2.0;
        let (sin, cos) = anchor.angle.sin_cos();
        let (ux, uy) = (cos * half, sin * half);
        let (nx, ny) = (-sin * BODY_WIDTH / 2.0, cos * BODY_WIDTH / 2.0);
        let corner = |along: f64, across: f64| Point {
            x: anchor.x + ux * along + nx * across,
            y: anchor.y + uy * along + ny * across,
        };
        let corners = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        reach.extend(filled(through(&corners, true), ink, items));
        if train.signaller_control {
            let path = through(&corners, true);
            stroked(path, CONTROL_COLOUR, 1.0, CONTROL_WIDTH, BODY, items);
        }
        if train.reminder.is_some() {
            let at = corner(1.0, -0.65);
            let disc = PathBuilder::from_circle(at.x as f32, at.y as f32, REMINDER_RADIUS as f32);
            filled(disc, REMINDER_COLOUR, items);
        }
        if let Some(head) = pieces.last() {
            let tail = path_tail(head, BODY_WIDTH * 0.35);
            let path = through(&tail, false);
            stroked(path, FRONT_COLOUR, 1.0, BODY_WIDTH, BODY, items);
        }
    }
    for (train, pieces) in &drawn {
        let Some(anchor) = label_anchor(pieces) else {
            continue;
        };
        let half = plate_length(&train.headcode) / 2.0;
        let (x, y) = (anchor.x, anchor.y);
        if let Some(bounds) = rect(x - half, y - half, x + half, y + half) {
            items.push(Item {
                bounds,
                shape: Shape::Letters {
                    text: train.headcode.clone(),
                    degrees: anchor.angle.to_degrees(),
                    x,
                    y,
                    long: false,
                },
            });
        }
    }
    if !long_refs {
        return reach;
    }
    for (train, pieces) in &drawn {
        let (Some(long), Some(corner)) = (&train.long_service_ref, top_left(pieces)) else {
            continue;
        };
        let (x, y) = (corner.x, corner.y - BODY_WIDTH / 2.0);
        let right = x + plate_length(long) + OUTLINE_REACH;
        if let Some(bounds) = rect(x, y - headcode::PLATE_HEIGHT - OUTLINE_REACH, right, y) {
            reach.push(bounds);
            items.push(Item {
                bounds,
                shape: Shape::Letters {
                    text: long.clone(),
                    degrees: 0.0,
                    x,
                    y,
                    long: true,
                },
            });
        }
    }
    reach
}

fn plate_length(text: &str) -> f64 {
    let glyphs = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    f64::from(glyphs) * headcode::GLYPH_WIDTH + headcode::PADDING
}
