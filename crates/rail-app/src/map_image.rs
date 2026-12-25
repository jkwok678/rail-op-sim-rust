//! A picture of the whole railway, composed without the window and written as a PNG.

mod overlay;
mod text;

use std::{collections::BTreeMap, io::Write as _, sync::Arc};

use rail_core::map::RailMap;
use rail_editor::image_size::{CellRect, ImageSize, grow_to_cells, image_size, image_tiles};
use rail_session::{
    file_stamp::{FileTime, file_stamp},
    operate_art::{crossing_art, operate_art},
};
use rail_sim::view_types::SimView;
use resvg::{
    tiny_skia::{
        Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, Pixmap, PixmapPaint, Rect,
        Stroke, Transform,
    },
    usvg,
};
use thiserror::Error;

use crate::{
    art::{ArtId, ArtLibrary, Palette, Rgb, signal_track_lie},
    camera::CELL_SIZE,
    headcode::{self, Plate},
    piece_art::PieceArt,
    scene::MapScene,
    scene_builder,
};

/// What the button and the menu are called.
pub const LABEL: &str = "Save map as an image";

/// The light theme's colours, which an image has whatever the window shows.
const PALETTE: Palette = Palette {
    rail: Rgb(0x0a, 0x0a, 0x0a),
    platform: Rgb(0x73, 0x73, 0x73),
};
const GRID: u32 = 0x173a40;
const GRID_ALPHA: f64 = 0.2;

/// Which picture is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Plain,
    Grid,
    Directions,
    Operating,
}

impl ImageKind {
    pub const ALL: [Self; 4] = [Self::Plain, Self::Grid, Self::Directions, Self::Operating];

    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "Plain",
            Self::Grid => "With the grid",
            Self::Directions => "With directions",
            Self::Operating => "As it is operating now",
        }
    }
}

/// What goes into the picture besides the railway.
#[derive(Clone, Debug)]
pub enum Content {
    Plain,
    Grid,
    Directions,
    /// All from one view, so a train and the signal behind it agree.
    Operating {
        view: Arc<SimView>,
        long_refs: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Request {
    pub map: Arc<RailMap>,
    pub content: Content,
    pub signals_on_right: bool,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum ImageError {
    #[error("The map is empty.")]
    Empty,
    #[error("The railway is too big for one image.")]
    TooBig,
    #[error("The image could not be made.")]
    Failed,
}

pub fn file_name(at: &FileTime) -> String {
    format!("railway {}.png", file_stamp(at))
}

/// One thing to draw, with where it reaches in world pixels, +Y down.
struct Item {
    bounds: Rect,
    shape: Shape,
}

enum Shape {
    /// One art file filling the cell the bounds are.
    Art(ArtId),
    Picture(Pixmap),
    Vector(Box<usvg::Tree>),
    Fill(Path, Color),
    Stroke(Path, Color, Stroke),
    /// A headcode, or a long service reference, made once the scale is known.
    Letters {
        text: String,
        degrees: f64,
        x: f64,
        y: f64,
        long: bool,
    },
}

fn colour(rgb: u32, alpha: f32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    let mut colour = Color::from_rgba8(r, g, b, u8::MAX);
    colour.set_alpha(alpha);
    colour
}

fn paint(colour: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(colour);
    paint.anti_alias = true;
    paint
}

fn rect(left: f64, top: f64, right: f64, bottom: f64) -> Option<Rect> {
    Rect::from_ltrb(left as f32, top as f32, right as f32, bottom as f32)
}

fn cell_bounds(x: f64, y: f64) -> Option<Rect> {
    let (cx, cy) = (x * CELL_SIZE, -y * CELL_SIZE);
    let half = CELL_SIZE / 2.0;
    rect(cx - half, cy - half, cx + half, cy + half)
}

fn join(a: Option<Rect>, b: Rect) -> Option<Rect> {
    match a {
        None => Some(b),
        Some(a) => Rect::from_ltrb(
            a.left().min(b.left()),
            a.top().min(b.top()),
            a.right().max(b.right()),
            a.bottom().max(b.bottom()),
        ),
    }
}

/// A picture ready to be written.
pub struct Composed {
    art: Arc<ArtLibrary>,
    items: Vec<Item>,
    size: ImageSize,
    /// The world position of the image's top left corner.
    origin: (f64, f64),
    grid: bool,
    signals_on_right: bool,
}

/// The track, fittings and elements, in the scene's order, as a view shows them.
fn cells(art: &ArtLibrary, scene: &MapScene, view: Option<&SimView>, items: &mut Vec<Item>) {
    let mut swaps = BTreeMap::new();
    for (cell, files) in operate_art(view) {
        if let Some(base) = scene.tracks.get(&(cell.gx, cell.gy)).and_then(|t| t.base) {
            // why: a missing file leaves the usual art.
            if let Ok(ids) = files
                .iter()
                .map(|f| art.id(f))
                .collect::<Result<Vec<_>, _>>()
            {
                swaps.insert(base, ids);
            }
        }
    }
    // why: RailOS draws moving barriers as closed to trains, and a picture has no flashing.
    let mut crossings = BTreeMap::new();
    for (cell, file) in crossing_art(view, false, false) {
        if let Some(at) = scene
            .tracks
            .get(&(cell.gx, cell.gy))
            .and_then(|t| t.crossing)
        {
            match file {
                None => crossings.insert(at, None),
                Some(file) => match art.id(&file) {
                    Ok(id) => crossings.insert(at, Some(id)),
                    Err(_) => None,
                },
            };
        }
    }
    for (at, cell) in scene.cells.iter().enumerate() {
        let Some(bounds) = cell_bounds(f64::from(cell.x), f64::from(cell.y)) else {
            continue;
        };
        let mut add = |id| {
            items.push(Item {
                bounds,
                shape: Shape::Art(id),
            });
        };
        match (swaps.get(&at), crossings.get(&at)) {
            (Some(stack), _) => stack.iter().copied().for_each(add),
            (None, Some(&crossing)) => crossing.into_iter().for_each(add),
            (None, None) => add(cell.art),
        }
    }
}

/// Lays the picture out: what is drawn, and how large it comes to.
pub fn compose(art: &Arc<ArtLibrary>, request: &Request) -> Result<Composed, ImageError> {
    let pieces = PieceArt::new(art).map_err(|_| ImageError::Failed)?;
    let scene = scene_builder::from_map(&pieces, &request.map);
    let view = match &request.content {
        Content::Operating { view, .. } => Some(view.as_ref()),
        Content::Plain | Content::Grid | Content::Directions => None,
    };

    // why: the cells' outer edges, so track at the border is not cut in half.
    let mut reach = None;
    for &(x, y) in scene.tracks.keys() {
        if let Some(bounds) = cell_bounds(f64::from(x), f64::from(y)) {
            reach = join(reach, bounds);
        }
    }
    for cell in &scene.cells {
        if let Some(bounds) = cell_bounds(f64::from(cell.x), f64::from(cell.y)) {
            reach = join(reach, bounds);
        }
    }
    for label in &scene.labels {
        if let Some(bounds) = cell_bounds(label.x, label.y) {
            reach = join(reach, bounds);
        }
    }

    let fonts = text::Fonts::load();
    let mut items = Vec::new();
    let pictures = text::pictures(&fonts, &scene, &mut items);
    cells(art, &scene, view, &mut items);
    let labels = text::labels(&fonts, &scene, &mut items);
    // why: a label's width is only known once it is laid out, and a picture or a
    // train's headcode can reach past the railway's own cells.
    for bounds in pictures.into_iter().chain(labels) {
        reach = join(reach, bounds);
    }
    match &request.content {
        Content::Plain | Content::Grid => {}
        Content::Directions => overlay::directions(&request.map, &mut items),
        Content::Operating { view, long_refs } => {
            for bounds in overlay::operating(view, *long_refs, &mut items) {
                reach = join(reach, bounds);
            }
        }
    }

    let reach = reach.ok_or(ImageError::Empty)?;
    let cells = grow_to_cells(CellRect {
        left: f64::from(reach.left()) / CELL_SIZE,
        bottom: -f64::from(reach.bottom()) / CELL_SIZE,
        right: f64::from(reach.right()) / CELL_SIZE,
        top: -f64::from(reach.top()) / CELL_SIZE,
    });
    let size = image_size(cells).ok_or(ImageError::TooBig)?;
    Ok(Composed {
        art: Arc::clone(art),
        items,
        size,
        origin: (cells.left * CELL_SIZE, -cells.top * CELL_SIZE),
        grid: matches!(request.content, Content::Grid),
        signals_on_right: request.signals_on_right,
    })
}

impl Composed {
    pub fn size(&self) -> ImageSize {
        self.size
    }

    /// Image pixels to the world pixel.
    fn scale(&self) -> f64 {
        f64::from(self.size.pixels_per_cell) / CELL_SIZE
    }

    /// The image pixel nearest a world position.
    fn pixel(&self, x: f64, y: f64) -> (i32, i32) {
        let at = |world: f64, origin: f64| ((world - origin) * self.scale() + 0.5).floor() as i32;
        (at(x, self.origin.0), at(y, self.origin.1))
    }

    /// Each art file used, baked at the image's scale.
    fn baked(&self) -> BTreeMap<ArtId, Pixmap> {
        let side = self.size.pixels_per_cell;
        let mut baked = BTreeMap::new();
        for item in &self.items {
            let Shape::Art(id) = item.shape else {
                continue;
            };
            if baked.contains_key(&id) {
                continue;
            }
            let Some(sprite) = self.art.sprite(id) else {
                continue;
            };
            let lie = self
                .art
                .name(id)
                .filter(|_| self.signals_on_right)
                .and_then(signal_track_lie);
            let pixels = match lie {
                Some(lie) => sprite.flipped(lie).bake(side, side, PALETTE),
                None => sprite.bake(side, side, PALETTE),
            };
            let Some(mut pixmap) = Pixmap::new(side, side) else {
                continue;
            };
            // why: baked as BGRA with straight alpha, as the window paints it.
            for (to, [b, g, r, a]) in pixmap
                .pixels_mut()
                .iter_mut()
                .zip(pixels.as_chunks::<4>().0.iter().copied())
            {
                *to = resvg::tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
            }
            baked.insert(id, pixmap);
        }
        baked
    }

    /// One line per cell boundary, under everything.
    fn draw_grid(&self, band: &mut Pixmap, top: u32) {
        let side = self.size.pixels_per_cell;
        // why: a line thinner than a pixel is drawn a pixel wide and fainter.
        let alpha = GRID_ALPHA * self.scale().min(1.0);
        let lines = paint(colour(GRID, alpha as f32));
        let mut fill = |x: u32, y: u32, width: u32, height: u32| {
            if let Some(line) = Rect::from_xywh(x as f32, y as f32, width as f32, height as f32) {
                band.fill_rect(line, &lines, Transform::identity(), None);
            }
        };
        let height = self.size.height.saturating_sub(top);
        for x in (0..=self.size.width).step_by(side.max(1) as usize) {
            fill(x.min(self.size.width - 1), 0, 1, height);
        }
        for y in (0..=self.size.height).step_by(side.max(1) as usize) {
            let y = y.min(self.size.height - 1);
            if let Some(y) = y.checked_sub(top) {
                fill(0, y, self.size.width, 1);
            }
        }
    }

    /// Draws what reaches into the rows from `top` onto `band`.
    fn draw(&self, band: &mut Pixmap, top: u32, art: &BTreeMap<ArtId, Pixmap>) {
        let scale = self.scale();
        let (first, last) = (
            self.origin.1 + f64::from(top) / scale,
            self.origin.1 + f64::from(top + band.height()) / scale,
        );
        let world = Transform::from_row(
            scale as f32,
            0.0,
            0.0,
            scale as f32,
            (-self.origin.0 * scale) as f32,
            (-self.origin.1 * scale - f64::from(top)) as f32,
        );
        let top = i32::try_from(top).unwrap_or(i32::MAX);
        let plain = PixmapPaint::default();
        for Item { bounds, shape } in &self.items {
            if f64::from(bounds.bottom()) < first || f64::from(bounds.top()) > last {
                continue;
            }
            match shape {
                Shape::Art(id) => {
                    let Some(pixmap) = art.get(id) else {
                        continue;
                    };
                    let (x, y) = self.pixel(f64::from(bounds.left()), f64::from(bounds.top()));
                    band.draw_pixmap(
                        x,
                        y - top,
                        pixmap.as_ref(),
                        &plain,
                        Transform::identity(),
                        None,
                    );
                }
                Shape::Picture(pixmap) => {
                    let place = world.pre_translate(bounds.left(), bounds.top()).pre_scale(
                        bounds.width() / pixmap.width() as f32,
                        bounds.height() / pixmap.height() as f32,
                    );
                    let smooth = PixmapPaint {
                        quality: FilterQuality::Bilinear,
                        ..PixmapPaint::default()
                    };
                    band.draw_pixmap(0, 0, pixmap.as_ref(), &smooth, place, None);
                }
                Shape::Vector(tree) => resvg::render(tree, world, &mut band.as_mut()),
                Shape::Fill(path, colour) => {
                    band.fill_path(path, &paint(*colour), FillRule::Winding, world, None);
                }
                Shape::Stroke(path, colour, stroke) => {
                    band.stroke_path(path, &paint(*colour), stroke, world, None);
                }
                Shape::Letters {
                    text,
                    degrees,
                    x,
                    y,
                    long,
                } => {
                    let plate: Plate = if *long {
                        headcode::outlined(text, scale)
                    } else {
                        headcode::letters(text, *degrees, scale)
                    };
                    let Ok(tree) = usvg::Tree::from_str(&plate.svg, &usvg::Options::default())
                    else {
                        continue;
                    };
                    let (x, y) = self.pixel(*x, *y);
                    let (x, y) = if *long {
                        (x, y - plate.height)
                    } else {
                        (x - plate.width / 2, y - plate.height / 2)
                    };
                    let place = Transform::from_translate(x as f32, (y - top) as f32);
                    resvg::render(&tree, place, &mut band.as_mut());
                }
            }
        }
    }

    /// The picture as a PNG, drawn and compressed a band of rows at a time, so
    /// that the whole of it is never held unpacked.
    pub fn png(&self) -> Result<Vec<u8>, ImageError> {
        let ImageSize { width, height, .. } = self.size;
        let art = self.baked();
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|_| ImageError::Failed)?;
        let mut stream = writer.stream_writer().map_err(|_| ImageError::Failed)?;
        let mut row = Vec::new();
        for tile in image_tiles(width, height).into_iter().filter(|t| t.x == 0) {
            let mut band = Pixmap::new(width, tile.height).ok_or(ImageError::Failed)?;
            band.fill(Color::WHITE);
            if self.grid {
                self.draw_grid(&mut band, tile.y);
            }
            self.draw(&mut band, tile.y, &art);
            for line in band.data().chunks_exact(width as usize * 4) {
                row.clear();
                // why: the paper is opaque, so every pixel on it is too.
                for &[r, g, b, _] in line.as_chunks::<4>().0 {
                    row.extend_from_slice(&[r, g, b]);
                }
                stream.write_all(&row).map_err(|_| ImageError::Failed)?;
            }
        }
        stream.finish().map_err(|_| ImageError::Failed)?;
        writer.finish().map_err(|_| ImageError::Failed)?;
        Ok(bytes)
    }
}

/// A line through the points, or `None` if there are fewer than two.
fn line(points: impl IntoIterator<Item = (f64, f64)>, close: bool) -> Option<Path> {
    let mut path = resvg::tiny_skia::PathBuilder::new();
    for (i, (x, y)) in points.into_iter().enumerate() {
        if i == 0 {
            path.move_to(x as f32, y as f32);
        } else {
            path.line_to(x as f32, y as f32);
        }
    }
    if close {
        path.close();
    }
    path.finish()
}

fn stroke(width: f64, line_cap: LineCap, line_join: LineJoin) -> Stroke {
    Stroke {
        width: width as f32,
        line_cap,
        line_join,
        ..Stroke::default()
    }
}
