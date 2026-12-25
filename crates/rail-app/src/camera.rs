//! Pan and zoom geometry between the screen and the grid of cells.
//!
//! The grid's +Y is up; the world and the screen have +Y down. A cell is centred
//! on its grid point, and screen positions are relative to the map's corner.

/// World pixels between adjacent cell centres.
pub const CELL_SIZE: f64 = 32.0;
pub const MIN_ZOOM: f64 = 0.25;
pub const MAX_ZOOM: f64 = 1.5;
/// why: a wheel notch scales the current zoom; a fixed step would feel different at each zoom.
pub const ZOOM_FACTOR: f64 = 1.1;
/// why: keys and buttons add a fixed step, unlike the wheel's scale.
pub const ZOOM_STEP: f64 = 0.1;
/// why: RailOS has one zoomed-out view, at a quarter size. Ours is continuous,
/// so half size is where crossing art stops being easy to read.
pub const ZOOMED_OUT: f64 = 0.5;
/// The zoom a cell is shown at when it is looked for from further out.
pub const DEFAULT_ZOOM: f64 = 1.0;
pub const FIT_PADDING: f64 = 40.0;
/// why: the opening view, which an empty map also goes back to as it has nothing to frame.
pub const FIT_EXTENT: f64 = 320.0;
/// why: a trackpad reports distances, and this many points feel like one wheel notch.
const PIXELS_PER_NOTCH: f64 = 40.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

pub const fn vec2(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}

/// An inclusive block of cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRange {
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
}

impl CellRange {
    pub fn containing(cells: impl IntoIterator<Item = (i32, i32)>) -> Option<Self> {
        cells.into_iter().fold(None, |range, (x, y)| {
            let range = range.unwrap_or(Self {
                min_x: x,
                max_x: x,
                min_y: y,
                max_y: y,
            });
            Some(Self {
                min_x: range.min_x.min(x),
                max_x: range.max_x.max(x),
                min_y: range.min_y.min(y),
                max_y: range.max_y.max(y),
            })
        })
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.min_x..=self.max_x).contains(&x) && (self.min_y..=self.max_y).contains(&y)
    }
}

/// A rectangle in world pixels, +Y down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl WorldRect {
    /// The cells' outer edges, so track at the border is not cut in half.
    pub fn around(cells: CellRange) -> Self {
        Self {
            left: (f64::from(cells.min_x) - 0.5) * CELL_SIZE,
            top: (-f64::from(cells.max_y) - 0.5) * CELL_SIZE,
            right: (f64::from(cells.max_x) + 0.5) * CELL_SIZE,
            bottom: (-f64::from(cells.min_y) + 0.5) * CELL_SIZE,
        }
    }
}

/// A rectangle in whole device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    /// A mouse wheel; positive is away from the user.
    Lines(f64),
    /// A trackpad, in points.
    Pixels(f64),
}

impl Scroll {
    /// How much this scroll scales the zoom. Away from the user zooms in.
    pub fn zoom_factor(self) -> f64 {
        let notches = match self {
            // why: the system's acceleration reports several lines a notch, and a notch is one step.
            Scroll::Lines(lines) if lines > 0.0 => 1.0,
            Scroll::Lines(lines) if lines < 0.0 => -1.0,
            Scroll::Lines(_) => 0.0,
            Scroll::Pixels(pixels) => pixels / PIXELS_PER_NOTCH,
        };
        ZOOM_FACTOR.powf(notches)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    zoom: f64,
    /// Where the world origin falls on the screen.
    pan: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::default(),
        }
    }
}

impl Camera {
    pub fn new(zoom: f64, pan: Vec2) -> Self {
        Self {
            zoom: clamp_zoom(zoom),
            pan,
        }
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    pub fn pan(&self) -> Vec2 {
        self.pan
    }

    pub fn world_to_screen(&self, world: Vec2) -> Vec2 {
        vec2(
            self.pan.x + world.x * self.zoom,
            self.pan.y + world.y * self.zoom,
        )
    }

    pub fn screen_to_world(&self, screen: Vec2) -> Vec2 {
        vec2(
            (screen.x - self.pan.x) / self.zoom,
            (screen.y - self.pan.y) / self.zoom,
        )
    }

    /// The screen position of a point in grid coordinates, such as a cell centre.
    pub fn grid_to_screen(&self, x: f64, y: f64) -> Vec2 {
        self.world_to_screen(vec2(x * CELL_SIZE, -y * CELL_SIZE))
    }

    pub fn cell_at(&self, screen: Vec2) -> (i32, i32) {
        let world = self.screen_to_world(screen);
        (nearest(world.x / CELL_SIZE), nearest(-world.y / CELL_SIZE))
    }

    pub fn pan_by(&mut self, delta: Vec2) {
        self.pan.x += delta.x;
        self.pan.y += delta.y;
    }

    /// The world point under `anchor` stays put.
    pub fn zoom_to(&mut self, zoom: f64, anchor: Vec2) {
        let world = self.screen_to_world(anchor);
        self.zoom = clamp_zoom(zoom);
        self.pan = vec2(
            anchor.x - world.x * self.zoom,
            anchor.y - world.y * self.zoom,
        );
    }

    pub fn zoom_by(&mut self, factor: f64, anchor: Vec2) {
        self.zoom_to(self.zoom * factor, anchor);
    }

    /// Centres the railway, as large as the zoom limits allow.
    pub fn fit(&mut self, railway: Option<CellRange>, viewport: Vec2) {
        let rect = railway.map_or(
            WorldRect {
                left: -FIT_EXTENT,
                top: -FIT_EXTENT,
                right: FIT_EXTENT,
                bottom: FIT_EXTENT,
            },
            WorldRect::around,
        );
        self.frame(rect, viewport);
    }

    /// Centres a rectangle of the world, as large as the zoom limits allow.
    pub fn frame(&mut self, rect: WorldRect, viewport: Vec2) {
        let zoom = ((viewport.x - FIT_PADDING * 2.0) / (rect.right - rect.left).max(1.0))
            .min((viewport.y - FIT_PADDING * 2.0) / (rect.bottom - rect.top).max(1.0));
        self.zoom = clamp_zoom(zoom);
        self.pan = vec2(
            viewport.x / 2.0 - (rect.left + rect.right) / 2.0 * self.zoom,
            viewport.y / 2.0 - (rect.top + rect.bottom) / 2.0 * self.zoom,
        );
    }

    /// The cells that show, even partly, in a viewport of this size.
    pub fn visible_cells(&self, viewport: Vec2) -> CellRange {
        let (min_x, max_y) = self.cell_at(Vec2::default());
        let (max_x, min_y) = self.cell_at(viewport);
        CellRange {
            min_x,
            max_x,
            min_y,
            max_y,
        }
    }

    /// Where a cell is painted, for a map whose corner is at `origin` on a
    /// display with `scale` device pixels to the point.
    pub fn cell_rect(&self, x: i32, y: i32, origin: Vec2, scale: f64) -> DeviceRect {
        // why: neighbours round the very same boundary, so no zoom leaves a gap or an overlap.
        let column = |edge: f64| nearest((origin.x + self.pan.x + edge * self.zoom) * scale);
        let row = |edge: f64| nearest((origin.y + self.pan.y + edge * self.zoom) * scale);
        let left = column((f64::from(x) - 0.5) * CELL_SIZE);
        let right = column((f64::from(x) + 0.5) * CELL_SIZE);
        let top = row((-f64::from(y) - 0.5) * CELL_SIZE);
        let bottom = row((-f64::from(y) + 0.5) * CELL_SIZE);
        DeviceRect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }
}

fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// The nearest whole number, halves up.
fn nearest(value: f64) -> i32 {
    // why: `as` saturates, which is right for a position far off any screen.
    (value + 0.5).floor() as i32
}

#[cfg(test)]
mod tests;
