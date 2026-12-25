//! Painting what editing puts over the railway: the grid, the standing marks, the gesture and pieces not yet placed.

use gpui_kit::{
    App, BorderStyle, Bounds, Context, PathBuilder, Rgba, Window, component::ActiveTheme as _,
    fill, point, px, quad, size,
};
use rail_core::timetable::Cell;
use rail_editor::marks::{
    END_COLOUR, GestureMarks, Leg, PREVIEW_COLOUR, STATE_INCOMPLETE_COLOUR, STATE_OK_COLOUR,
};
use rail_session::operate_geometry::{Point, edge_point};
use std::{collections::BTreeSet, sync::Arc};

use super::{HALF, Labels, Look, MapView, PLAIN, overlay::Line};
use crate::{art::Palette, camera::CELL_SIZE, scene::MapScene};

/// why: the web app's grid line, the colour of its page's lettering at a fifth.
const GRID_LIGHT: u32 = 0x173a40;
const GRID_DARK: u32 = 0xd7ece8;
const GRID_ALPHA: f32 = 0.2;

/// why: adjacent cell outlines stay distinct instead of merging.
const OUTLINE_INSET: f64 = 2.0;
const GESTURE_WIDTH: f64 = 3.0;
const STATE_WIDTH: f64 = 1.5;
const STATE_FILL_ALPHA: f32 = 0.16;
const STATE_OUTLINE_ALPHA: f32 = 0.85;
const STATE_CONNECTOR_ALPHA: f32 = 0.7;
const STATE_CONNECTOR_WIDTH: f64 = 2.0;
const DASH: f64 = 8.0;

const SECTION_COLOUR: u32 = 0xa855f7;
/// why: translucent so the speed and length colours underneath stay readable.
const SECTION_ALPHA: u8 = 140;

const LEG_ONE_WAY: u32 = 0x22c55e;
const LEG_BOTH_WAYS: u32 = 0xa855f7;
const ARROW_ONE_WAY: u32 = 0x166534;
const ARROW_BOTH_WAYS: u32 = 0x6b21a8;
/// why: the art draws rails 2px wide in a 16px viewBox, so this covers a rail with a little to spare.
const LEG_WIDTH: f64 = CELL_SIZE * 0.16;
const ARROW_OFFSET: f64 = CELL_SIZE * 0.32;
const ARROW_SIZE: f64 = CELL_SIZE * 0.16;

/// why: wider than the rails in the art, so none of their colour shows beside the line.
const HEAT_WIDTH: f64 = CELL_SIZE * 0.2;
const HEAT_OUTLINE_WIDTH: f64 = CELL_SIZE * 0.3;
/// why: mid grey stands out from a light and a dark map alike.
const HEAT_OUTLINE: u32 = 0x808080;

/// why: how much of the original goes while its cut is held.
const DIMMING: f32 = 0.65;

fn with_alpha(colour: u32, alpha: f32) -> Rgba {
    Rgba {
        a: alpha,
        ..gpui_kit::rgb(colour)
    }
}

fn solid(colour: u32) -> Rgba {
    gpui_kit::rgb(colour)
}

fn centre(cell: Cell) -> Point {
    Point {
        x: f64::from(cell.gx) * CELL_SIZE,
        y: -f64::from(cell.gy) * CELL_SIZE,
    }
}

/// The pieces of a dashed line from `a` to `b`.
fn dashes(a: Point, b: Point, into: &mut Vec<[Point; 2]>) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx.hypot(dy);
    if length == 0.0 {
        return;
    }
    let at = |d: f64| Point {
        x: a.x + dx / length * d,
        y: a.y + dy / length * d,
    };
    let mut from = 0.0;
    while from < length {
        into.push([at(from), at((from + DASH).min(length))]);
        from += DASH * 2.0;
    }
}

fn leg_path(leg: Leg) -> [Point; 3] {
    let Leg { cell, entry, exit } = leg;
    [
        edge_point(cell.gx, cell.gy, entry),
        centre(cell),
        edge_point(cell.gx, cell.gy, exit),
    ]
}

/// The corners of the arrow on a leg, which points from its entry toward its exit.
fn arrow(leg: Leg) -> [Point; 3] {
    let middle = centre(leg.cell);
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
    // why: travel is the chord from the entry edge toward the exit, not either link alone.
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

impl MapView {
    /// One line per cell boundary, so the grid is the cells that things are placed in.
    pub(super) fn paint_grid(&self, window: &mut Window, cx: &App) {
        if !self.grid {
            return;
        }
        let zoom = self.camera.zoom();
        let scale = f64::from(window.scale_factor());
        // why: a line thinner than a pixel is drawn a pixel wide and fainter.
        let width = zoom.max(1.0 / scale);
        let colour = with_alpha(
            if cx.theme().mode.is_dark() {
                GRID_DARK
            } else {
                GRID_LIGHT
            },
            GRID_ALPHA * (zoom * scale).min(1.0) as f32,
        );
        let visible = self.camera.visible_cells(self.viewport());
        let viewport = self.viewport();
        let mut line = |x: f64, y: f64, wide: f64, high: f64| {
            let corner = self.bounds.origin + point(px(x as f32), px(y as f32));
            window.paint_quad(fill(
                Bounds::new(corner, size(px(wide as f32), px(high as f32))),
                colour,
            ));
        };
        for column in visible.min_x..=visible.max_x.saturating_add(1) {
            let at = self.camera.grid_to_screen(f64::from(column) - 0.5, 0.0);
            line(at.x - width / 2.0, 0.0, width, viewport.y);
        }
        for row in visible.min_y..=visible.max_y.saturating_add(1) {
            let at = self.camera.grid_to_screen(0.0, f64::from(row) - 0.5);
            line(0.0, at.y - width / 2.0, viewport.x, width);
        }
    }

    pub(super) fn paint_heat(&self, window: &mut Window) {
        let Some(edit) = &self.edit else {
            return;
        };
        let heat = &edit.standing.heat;
        self.stroke(
            heat.iter()
                .flat_map(|(_, paths)| paths.iter().map(Vec::as_slice)),
            HEAT_OUTLINE_WIDTH,
            solid(HEAT_OUTLINE),
            Line::Band,
            window,
        );
        for (colour, paths) in heat {
            self.stroke(
                paths.iter().map(Vec::as_slice),
                HEAT_WIDTH,
                solid(*colour),
                Line::Band,
                window,
            );
        }
    }

    /// A square on a cell, `inset` world pixels inside its edges, its border centred on them.
    fn cell_square(
        &self,
        cell: Cell,
        inset: f64,
        wash: Option<Rgba>,
        border: Option<(f64, Rgba)>,
        window: &mut Window,
    ) {
        let middle = centre(cell);
        if !self.seen(&[middle], CELL_SIZE) {
            return;
        }
        let width = border.map_or(0.0, |(width, _)| width);
        let half = CELL_SIZE / 2.0 - inset + width / 2.0;
        let corner = self.on_screen(Point {
            x: middle.x - half,
            y: middle.y - half,
        });
        let side = self.scaled(half * 2.0);
        window.paint_quad(quad(
            Bounds::new(corner, size(side, side)),
            px(0.),
            wash.unwrap_or_default(),
            self.scaled(width),
            border.map_or_else(Rgba::default, |(_, colour)| colour),
            BorderStyle::Solid,
        ));
    }

    fn paint_links(&self, window: &mut Window) {
        let Some(edit) = &self.edit else {
            return;
        };
        let standing = &edit.standing;
        for &(cell, colour) in &standing.links {
            let wash = with_alpha(colour, STATE_FILL_ALPHA);
            self.cell_square(cell, OUTLINE_INSET, Some(wash), None, window);
        }
        // why: paired over unpaired, so a shared edge reads as paired.
        for wanted in [STATE_INCOMPLETE_COLOUR, STATE_OK_COLOUR] {
            for &(cell, colour) in standing.links.iter().filter(|(_, c)| *c == wanted) {
                let border = (STATE_WIDTH, with_alpha(colour, STATE_OUTLINE_ALPHA));
                self.cell_square(cell, OUTLINE_INSET, None, Some(border), window);
            }
        }
        let lines: Vec<[Point; 2]> = standing
            .link_lines
            .iter()
            .map(|&(a, b)| [centre(a), centre(b)])
            .collect();
        self.stroke(
            lines.iter().map(|line| line.as_slice()),
            STATE_CONNECTOR_WIDTH,
            with_alpha(STATE_OK_COLOUR, STATE_CONNECTOR_ALPHA),
            Line::Band,
            window,
        );
    }

    fn paint_arrows<'a>(
        &self,
        legs: impl Iterator<Item = &'a Leg>,
        colour: u32,
        window: &mut Window,
    ) {
        let mut builder = PathBuilder::fill();
        let mut any = false;
        for &leg in legs {
            if !self.seen(&[centre(leg.cell)], CELL_SIZE) {
                continue;
            }
            let [tip, left, right] = arrow(leg);
            builder.move_to(self.on_screen(tip));
            builder.line_to(self.on_screen(left));
            builder.line_to(self.on_screen(right));
            builder.close();
            any = true;
        }
        // why: fails only for a shape with nothing to fill.
        if any && let Ok(path) = builder.build() {
            window.paint_path(path, solid(colour));
        }
    }

    fn paint_directions(&self, preview: &[Leg], preview_colour: u32, window: &mut Window) {
        let Some(edit) = &self.edit else {
            return;
        };
        let directions = &edit.standing.directions;
        // why: one-way, then two-way, so a shared half-cell reads purple.
        for (both, colour) in [(false, LEG_ONE_WAY), (true, LEG_BOTH_WAYS)] {
            let paths: Vec<[Point; 3]> = directions
                .iter()
                .filter(|(_, two_way)| *two_way == both)
                .map(|&(leg, _)| leg_path(leg))
                .collect();
            self.stroke(
                paths.iter().map(|path| path.as_slice()),
                LEG_WIDTH,
                solid(colour),
                Line::Round,
                window,
            );
        }
        let previewed: Vec<[Point; 3]> = preview.iter().map(|&leg| leg_path(leg)).collect();
        self.stroke(
            previewed.iter().map(|path| path.as_slice()),
            LEG_WIDTH,
            solid(preview_colour),
            Line::Round,
            window,
        );
        for (both, colour) in [(false, ARROW_ONE_WAY), (true, ARROW_BOTH_WAYS)] {
            let legs = directions
                .iter()
                .filter(|(_, two_way)| *two_way == both)
                .map(|(leg, _)| leg);
            self.paint_arrows(legs, colour, window);
        }
    }

    /// The standing marks, then what the gesture under way shows.
    pub(super) fn paint_marks(
        &mut self,
        marks: &GestureMarks,
        palette: Palette,
        window: &mut Window,
        cx: &App,
    ) {
        self.paint_links(window);
        if !marks.section.is_empty() {
            let visible = self.camera.visible_cells(self.viewport());
            let look = Look {
                tint: Some(SECTION_COLOUR),
                alpha: SECTION_ALPHA,
            };
            let mut done = BTreeSet::new();
            for &cell in &marks.section {
                if !visible.contains(cell.gx, cell.gy) || !done.insert((cell.gx, cell.gy)) {
                    continue;
                }
                if let Some(art) = self.set_art(cell, cx) {
                    self.paint_art(art, (cell.gx, cell.gy), look, palette, window);
                }
            }
        }
        let route: Vec<Point> = marks.route_line.iter().map(|&cell| centre(cell)).collect();
        self.stroke(
            [route.as_slice()],
            GESTURE_WIDTH,
            solid(PREVIEW_COLOUR),
            Line::Round,
            window,
        );
        if let Some((a, b)) = marks.link_line {
            let mut pieces = Vec::new();
            dashes(centre(a), centre(b), &mut pieces);
            self.stroke(
                pieces.iter().map(|line| line.as_slice()),
                GESTURE_WIDTH,
                solid(PREVIEW_COLOUR),
                Line::Round,
                window,
            );
        }
        self.paint_directions(&marks.route_legs, marks.route_colour, window);
        // why: the picked end after the start, and both last, so a pick is never buried.
        for end in [false, true] {
            for &(cell, colour) in &marks.outlines {
                if (colour == END_COLOUR) == end {
                    let border = (GESTURE_WIDTH, solid(colour));
                    self.cell_square(cell, OUTLINE_INSET, None, Some(border), window);
                }
            }
        }
    }

    /// The piece about to be placed, the held one over its dimmed original, and area outlines.
    pub(super) fn paint_pieces(
        &mut self,
        marks: &GestureMarks,
        held: Option<(Arc<MapScene>, Cell)>,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((piece, cell)) = marks.ghost
            && let Some(art) = self.ghost_art(piece)
        {
            let look = Look {
                alpha: HALF,
                ..PLAIN
            };
            self.paint_art(art, (cell.gx, cell.gy), look, palette, window);
        }
        if let Some(area) = marks.dimmed {
            // why: what is under the veil is drawn on the page's colour, so this fades it in either theme.
            let [near, far] = Self::area_edges(area);
            let bounds = Bounds::from_corners(self.on_screen(near), self.on_screen(far));
            window.paint_quad(fill(bounds, cx.theme().background.opacity(DIMMING)));
        }
        if let Some((scene, at)) = held {
            self.paint_held_pictures(&scene, at, window, cx);
            let visible = self.camera.visible_cells(self.viewport());
            let look = Look {
                alpha: HALF,
                ..PLAIN
            };
            for cell in &scene.cells {
                let (x, y) = (cell.x + at.gx, cell.y + at.gy);
                if visible.contains(x, y) {
                    self.paint_art(cell.art, (x, y), look, palette, window);
                }
            }
            let labels = Labels {
                scene: &scene,
                at,
                opacity: 0.5,
                moved: None,
            };
            self.paint_labels(labels, None, window, cx);
        }
        let mut areas: Vec<(u32, Vec<[Point; 2]>)> = Vec::new();
        for &(area, colour) in &marks.areas {
            let [a, c] = Self::area_edges(area);
            let b = Point { x: c.x, y: a.y };
            let d = Point { x: a.x, y: c.y };
            let mut pieces = Vec::new();
            for (from, to) in [(a, b), (b, c), (c, d), (d, a)] {
                dashes(from, to, &mut pieces);
            }
            areas.push((colour, pieces));
        }
        for (colour, pieces) in areas {
            self.stroke(
                pieces.iter().map(|line| line.as_slice()),
                GESTURE_WIDTH,
                solid(colour),
                Line::Body,
                window,
            );
        }
    }
}
