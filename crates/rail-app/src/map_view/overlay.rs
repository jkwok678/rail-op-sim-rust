//! Painting operate mode over the railway: routes, failures, then trains.

use gpui_kit::{
    App, BorderStyle, Bounds, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Rgba,
    StrokeOptions, Window, component::ActiveTheme as _, point, px, quad, size,
};
use rail_session::operate_geometry::{
    Anchor, CELL_SIZE, Point, label_anchor, path_tail, top_left, train_color, train_paths,
};
use rail_sim::{types::RouteKind, view_types::TrainView};

use super::{Key, MapView, operate::FlashPhase, paint_at};
use crate::{
    camera::{DeviceRect, WorldRect, ZOOMED_OUT, vec2},
    headcode::{self, Plate},
};

/// why: these are the colours RailOS draws for each route kind.
fn route_colour(kind: RouteKind) -> u32 {
    match kind {
        RouteKind::Auto => 0x0ea5e9,
        RouteKind::Preferred => 0x10b981,
        RouteKind::Unrestricted => 0xef4444,
    }
}

const ROUTE_ALPHA: f32 = 0.55;
const ROUTE_WIDTH: f64 = CELL_SIZE * 0.3;
/// why: one colour for every kind, so the start and via points read as clicks, not as a route.
const MARK_COLOUR: u32 = 0xf59e0b;
const MARK_RADIUS: f64 = CELL_SIZE * 0.35;
const MARK_WIDTH: f64 = CELL_SIZE * 0.12;
/// why: violet is none of the three route colours, so a lock is never read as a route.
const LOCK_COLOUR: u32 = 0x7c3aed;
/// why: a cross has no direction to get wrong and shows without colour, so it reads for colour-blind users. White under dark keeps it visible on light and dark maps.
const LOCK_CROSSES: [(u32, f64); 2] = [(0xffffff, CELL_SIZE * 0.14), (0x1e1b4b, CELL_SIZE * 0.07)];
const LOCK_CROSS_HALF: f64 = CELL_SIZE * 0.2;
const FAILURE_WIDTH: f64 = CELL_SIZE * 0.1;
const FAILURE_CORNER: f64 = CELL_SIZE * 0.25;
const BODY_WIDTH: f64 = headcode::PLATE_HEIGHT;
const FRONT_COLOUR: u32 = 0xdc2626;
const CONTROL_COLOUR: u32 = 0xd97706;
const CONTROL_WIDTH: f64 = 2.0;
const REMINDER_COLOUR: u32 = 0x0284c7;
const REMINDER_RADIUS: f64 = 3.0;

fn solid(colour: u32) -> Rgba {
    gpui_kit::rgb(colour)
}

fn faded(colour: u32) -> Rgba {
    Rgba {
        a: ROUTE_ALPHA,
        ..solid(colour)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Line {
    /// Flat ends and rounded corners, for routes.
    Band,
    /// Flat ends and sharp corners, for trains.
    Body,
    Round,
}

/// Which of the letters' pictures.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Lettering {
    Headcode,
    LongRef,
}

struct DrawnTrain<'a> {
    train: &'a TrainView,
    pieces: Vec<Vec<Point>>,
    anchor: Anchor,
}

impl MapView {
    pub(super) fn on_screen(&self, at: Point) -> gpui_kit::Point<Pixels> {
        let screen = self.camera.world_to_screen(vec2(at.x, at.y));
        self.bounds.origin + point(px(screen.x as f32), px(screen.y as f32))
    }

    /// A length in the world as it comes out on screen.
    pub(super) fn scaled(&self, world: f64) -> Pixels {
        px((world * self.camera.zoom()) as f32)
    }

    /// Whether anything within `reach` of the points may show.
    pub(super) fn seen(&self, points: &[Point], reach: f64) -> bool {
        let Some(first) = points.first() else {
            return false;
        };
        let around = points.iter().fold(
            WorldRect {
                left: first.x,
                top: first.y,
                right: first.x,
                bottom: first.y,
            },
            |rect, p| WorldRect {
                left: rect.left.min(p.x),
                top: rect.top.min(p.y),
                right: rect.right.max(p.x),
                bottom: rect.bottom.max(p.y),
            },
        );
        let near = self.camera.screen_to_world(vec2(0.0, 0.0));
        let far = self.camera.screen_to_world(self.viewport());
        around.right + reach >= near.x
            && around.left - reach <= far.x
            && around.bottom + reach >= near.y
            && around.top - reach <= far.y
    }

    /// Strokes each of the lines, all as one shape.
    pub(super) fn stroke<'a>(
        &self,
        lines: impl IntoIterator<Item = &'a [Point]>,
        width: f64,
        colour: Rgba,
        line: Line,
        window: &mut Window,
    ) {
        let (line_cap, line_join) = match line {
            Line::Band => (LineCap::Butt, LineJoin::Round),
            Line::Body => (LineCap::Butt, LineJoin::Miter),
            Line::Round => (LineCap::Round, LineJoin::Round),
        };
        let mut builder =
            PathBuilder::stroke(self.scaled(width)).with_style(PathStyle::Stroke(StrokeOptions {
                line_width: f32::from(self.scaled(width)),
                line_cap,
                line_join,
                ..StrokeOptions::default()
            }));
        let mut any = false;
        for points in lines {
            let Some((&first, rest)) = points.split_first() else {
                continue;
            };
            if rest.is_empty() || !self.seen(points, width) {
                continue;
            }
            builder.move_to(self.on_screen(first));
            for &p in rest {
                builder.line_to(self.on_screen(p));
            }
            any = true;
        }
        // why: fails only for a shape with nothing to fill, which needs no painting.
        if any && let Ok(path) = builder.build() {
            window.paint_path(path, colour);
        }
    }

    /// A square or a disc in the world, filled or ringed just inside its edge.
    fn square(
        &self,
        centre: Point,
        half: f64,
        corner: f64,
        fill: Option<Rgba>,
        border: Option<(f64, Rgba)>,
        window: &mut Window,
    ) {
        if !self.seen(&[centre], half) {
            return;
        }
        let side = self.scaled(half * 2.0);
        let corner_of = self.on_screen(Point {
            x: centre.x - half,
            y: centre.y - half,
        });
        let none = Rgba::default();
        let (width, edge) = border.map_or((px(0.), none), |(w, c)| (self.scaled(w), c));
        window.paint_quad(quad(
            Bounds::new(corner_of, size(side, side)),
            self.scaled(corner),
            fill.unwrap_or(none),
            width,
            edge,
            BorderStyle::Solid,
        ));
    }

    fn paint_routes(&self, window: &mut Window) {
        let bands = |route: &super::operate::RouteBand, window: &mut Window| {
            // why: a linked-track hop is two pieces with flat ends, so the band stops on the cell edge.
            self.stroke(
                route.pieces.iter().map(Vec::as_slice),
                ROUTE_WIDTH,
                faded(route_colour(route.kind)),
                Line::Band,
                window,
            );
        };
        for route in &self.operate.routes {
            bands(route, window);
        }
        if self.operate.flash_on == FlashPhase::Lit
            && let Some(route) = &self.operate.pending
        {
            bands(route, window);
        }
        for lock in &self.operate.locks {
            self.stroke(
                lock.pieces.iter().map(Vec::as_slice),
                ROUTE_WIDTH,
                faded(LOCK_COLOUR),
                Line::Band,
                window,
            );
            let crosses: Vec<[Point; 2]> = lock
                .cells
                .iter()
                .flat_map(|cell| {
                    let (x, y) = centre_of(cell.gx, cell.gy);
                    let h = LOCK_CROSS_HALF;
                    let at = |dx: f64, dy: f64| Point {
                        x: x + dx,
                        y: y + dy,
                    };
                    [[at(-h, -h), at(h, h)], [at(-h, h), at(h, -h)]]
                })
                .collect();
            for (colour, width) in LOCK_CROSSES {
                self.stroke(
                    crosses.iter().map(|line| line.as_slice()),
                    width,
                    solid(colour),
                    Line::Round,
                    window,
                );
            }
        }
        if self.view().is_some() {
            for mark in &self.operate.marks {
                let (x, y) = centre_of(mark.gx, mark.gy);
                let outer = MARK_RADIUS + MARK_WIDTH / 2.0;
                self.square(
                    Point { x, y },
                    outer,
                    outer,
                    None,
                    Some((MARK_WIDTH, solid(MARK_COLOUR))),
                    window,
                );
            }
        }
    }

    /// why: an outline is lost when zoomed out, so a solid square flashes there instead, as in RailOS.
    fn paint_failures(&self, window: &mut Window, cx: &App) {
        let colour = solid(if cx.theme().mode.is_dark() {
            0xffffff
        } else {
            0x000000
        });
        let zoomed_out = self.zoomed_out();
        if zoomed_out && self.operate.flash_on == FlashPhase::Dark {
            return;
        }
        for failure in self.view().iter().flat_map(|view| &view.failures) {
            let (x, y) = centre_of(failure.gx, failure.gy);
            let (fill, border) = if zoomed_out {
                (Some(colour), None)
            } else {
                (None, Some((FAILURE_WIDTH, colour)))
            };
            self.square(
                Point { x, y },
                CELL_SIZE / 2.0,
                FAILURE_CORNER,
                fill,
                border,
                window,
            );
        }
    }

    /// Paints every train, and says how many showed and how many long references.
    fn paint_trains(&mut self, window: &mut Window, cx: &mut App) -> (usize, usize) {
        // why: taken out so that painting can borrow the rest of the view.
        let trains = std::mem::take(&mut self.operate.trains);
        let drawn: Vec<DrawnTrain<'_>> = trains
            .iter()
            .filter_map(|train| {
                // why: a train mid-hop is two pieces, so nothing is drawn across the map between them.
                let mut pieces = train_paths(train);
                pieces.retain(|points| points.len() >= 2);
                let anchor = label_anchor(&pieces)?;
                pieces
                    .iter()
                    .any(|points| self.seen(points, CELL_SIZE * 2.0))
                    .then_some(DrawnTrain {
                        train,
                        pieces,
                        anchor,
                    })
            })
            .collect();
        for train in &drawn {
            self.paint_body(train, window);
        }
        for train in &drawn {
            let at = Point {
                x: train.anchor.x,
                y: train.anchor.y,
            };
            let degrees = train.anchor.angle.to_degrees();
            self.paint_letters(
                Lettering::Headcode,
                &train.train.headcode,
                degrees,
                at,
                window,
                cx,
            );
        }
        let mut long_refs = 0;
        if self.operate.long_refs && self.camera.zoom() > ZOOMED_OUT {
            for train in &drawn {
                if let Some(long) = &train.train.long_service_ref
                    && let Some(corner) = top_left(&train.pieces)
                {
                    let at = Point {
                        x: corner.x,
                        y: corner.y - BODY_WIDTH / 2.0,
                    };
                    self.paint_letters(Lettering::LongRef, long, 0.0, at, window, cx);
                    long_refs += 1;
                }
            }
        }
        let count = drawn.len();
        self.operate.trains = trains;
        (count, long_refs)
    }

    fn paint_body(&self, drawn: &DrawnTrain<'_>, window: &mut Window) {
        let DrawnTrain {
            train,
            pieces,
            anchor,
        } = drawn;
        let colour = solid(train_color(train));
        self.stroke(
            pieces.iter().map(Vec::as_slice),
            BODY_WIDTH,
            colour,
            Line::Body,
            window,
        );
        // why: the plate is the body colour so the headcode stays readable on a short train.
        let glyphs = u32::try_from(train.headcode.chars().count()).unwrap_or(u32::MAX);
        let half = (f64::from(glyphs) * headcode::GLYPH_WIDTH + headcode::PADDING) / 2.0;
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
        let [first, rest @ ..] = corners;
        let mut plate = PathBuilder::fill();
        plate.move_to(self.on_screen(first));
        for p in rest {
            plate.line_to(self.on_screen(p));
        }
        plate.close();
        if let Ok(path) = plate.build() {
            window.paint_path(path, colour);
        }
        if train.signaller_control {
            let width = self.scaled(CONTROL_WIDTH);
            let mut outline = PathBuilder::stroke(width);
            outline.move_to(self.on_screen(first));
            for p in rest {
                outline.line_to(self.on_screen(p));
            }
            outline.close();
            if let Ok(path) = outline.build() {
                window.paint_path(path, solid(CONTROL_COLOUR));
            }
        }
        if train.reminder.is_some() {
            self.square(
                corner(1.0, -0.65),
                REMINDER_RADIUS,
                REMINDER_RADIUS,
                Some(solid(REMINDER_COLOUR)),
                None,
                window,
            );
        }
        if let Some(head) = pieces.last() {
            let tail = path_tail(head, BODY_WIDTH * 0.35);
            self.stroke(
                [tail.as_slice()],
                BODY_WIDTH,
                solid(FRONT_COLOUR),
                Line::Body,
                window,
            );
        }
    }

    /// Text turned about `at`, or for a long reference standing on it.
    fn paint_letters(
        &mut self,
        lettering: Lettering,
        text: &str,
        degrees: f64,
        at: Point,
        window: &mut Window,
        cx: &mut App,
    ) {
        let scale = self.camera.zoom() * f64::from(window.scale_factor());
        let key = Key::Letters {
            lettering,
            text: text.to_owned(),
            // why: a tenth of a degree is under a pixel over the length of a headcode.
            turn: (degrees * 10.0).round_ties_even() as i32,
            scale: scale.to_bits(),
        };
        let image = match self.cache.get(&key) {
            Some(image) => image,
            None => {
                let plate: Plate = match lettering {
                    Lettering::Headcode => headcode::letters(text, degrees, scale),
                    Lettering::LongRef => headcode::outlined(text, scale),
                };
                let Some(image) = headcode::rasterise(&cx.svg_renderer(), &plate) else {
                    return;
                };
                let bytes = image.as_bytes(0).map_or(0, <[u8]>::len);
                self.cache.insert(key, image.clone(), bytes);
                image
            }
        };
        let pixels = image.size(0);
        let (width, height) = (i32::from(pixels.width), i32::from(pixels.height));
        let device = f64::from(window.scale_factor());
        let screen = self.on_screen(at);
        let to_device = |v: Pixels| (f64::from(f32::from(v)) * device + 0.5).floor() as i32;
        let (x, y) = (to_device(screen.x), to_device(screen.y));
        let (x, y) = match lettering {
            Lettering::Headcode => (x - width / 2, y - height / 2),
            Lettering::LongRef => (x, y - height),
        };
        paint_at(
            image,
            DeviceRect {
                x,
                y,
                width,
                height,
            },
            window,
        );
    }

    pub(super) fn paint_operate(&mut self, window: &mut Window, cx: &mut App) -> (usize, usize) {
        self.paint_routes(window);
        self.paint_failures(window, cx);
        self.paint_trains(window, cx)
    }
}

fn centre_of(gx: i32, gy: i32) -> (f64, f64) {
    (f64::from(gx) * CELL_SIZE, -f64::from(gy) * CELL_SIZE)
}
