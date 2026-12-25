//! The labels, and the pictures behind the track, which may be a box with a name.

use std::sync::Arc;

use rail_core::map::{
    picture_size::{PICTURE_PIXELS_PER_CELL, picture_size},
    pictures::{PictureImage, PictureType, picture_bytes},
};
use resvg::{
    tiny_skia::{ColorU8, LineCap, LineJoin, PathBuilder, Pixmap, Rect},
    usvg::{self, fontdb},
};

use super::{Item, Shape, colour, rect, stroke};
use crate::{art::Rgb, camera::CELL_SIZE, fonts::UI_FAMILY, map_view::label_size, scene::MapScene};

/// why: the window's, so an image's labels sit where the map's do.
const LINE_HEIGHT: f64 = 1.3;
const FOREGROUND: Rgb = Rgb(0x0a, 0x0a, 0x0a);
const MUTED: Rgb = Rgb(0x73, 0x73, 0x73);
/// why: 2 MB of plain colour can unpack to many GB. This many take 400 MB.
const MAX_PIXELS: f64 = 100_000_000.0;
/// why: the name comes from a file and has no limit.
const MAX_NAME: usize = 60;

const REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/barlow/Barlow-Regular.ttf");
const FACES: [&[u8]; 4] = [
    REGULAR,
    include_bytes!("../../../../assets/fonts/barlow/Barlow-Bold.ttf"),
    include_bytes!("../../../../assets/fonts/barlow/Barlow-Italic.ttf"),
    include_bytes!("../../../../assets/fonts/barlow/Barlow-BoldItalic.ttf"),
];

/// The bundled faces alone, so an image's text is the same on every system.
pub(super) struct Fonts {
    options: usvg::Options<'static>,
    /// How far the face reaches over and under its baseline, in ems.
    ascent: f64,
    descent: f64,
}

#[derive(Clone, Copy)]
struct Face {
    bold: bool,
    italic: bool,
    colour: Rgb,
}

impl Fonts {
    pub(super) fn load() -> Self {
        let mut database = fontdb::Database::new();
        for face in FACES {
            database.load_font_data(face.to_vec());
        }
        let options = usvg::Options {
            fontdb: Arc::new(database),
            ..usvg::Options::default()
        };
        let (ascent, descent) = ttf_parser::Face::parse(REGULAR, 0).map_or((1.0, 0.2), |face| {
            let em = f64::from(face.units_per_em());
            (
                f64::from(face.ascender()) / em,
                -f64::from(face.descender()) / em,
            )
        });
        Self {
            options,
            ascent,
            descent,
        }
    }

    /// One line of text in a box of [`LINE_HEIGHT`] whose top left corner is at
    /// `x`, `top`, with how wide it came out.
    fn line(&self, text: &str, x: f64, top: f64, size: f64, face: Face) -> Option<(Item, f64)> {
        let mut escaped = String::new();
        for c in text.chars() {
            match c {
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                c if c.is_control() || c == '\u{fffe}' || c == '\u{ffff}' => escaped.push(' '),
                c => escaped.push(c),
            }
        }
        let height = size * LINE_HEIGHT;
        let baseline =
            top + (height - (self.ascent + self.descent) * size) / 2.0 + self.ascent * size;
        let Rgb(r, g, b) = face.colour;
        let weight = if face.bold { "bold" } else { "normal" };
        let style = if face.italic { "italic" } else { "normal" };
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><text x="{x}" y="{baseline}" xml:space="preserve" font-family="{UI_FAMILY}" font-size="{size}" font-weight="{weight}" font-style="{style}" fill="#{r:02x}{g:02x}{b:02x}">{escaped}</text></svg>"##
        );
        let tree = usvg::Tree::from_str(&svg, &self.options).ok()?;
        // why: text with no glyph in these faces leaves an empty group, with no width.
        let width = (f64::from(tree.root().abs_bounding_box().right()) - x).max(0.0);
        let bounds = rect(x, top, x + width.max(1.0), top + height)?;
        let item = Item {
            bounds,
            shape: Shape::Vector(Box::new(tree)),
        };
        Some((item, width))
    }
}

/// The labels of the map, and where each reaches.
pub(super) fn labels(fonts: &Fonts, scene: &MapScene, items: &mut Vec<Item>) -> Vec<Rect> {
    let mut reach = Vec::new();
    for label in &scene.labels {
        let Some(size) = label_size(label.point_size, 1.0).map(f64::from) else {
            continue;
        };
        let lines: Vec<&str> = label
            .text
            .split("\r\n")
            .flat_map(|line| line.split(['\r', '\n']))
            .collect();
        let line_height = size * LINE_HEIGHT;
        let half_height = line_height * lines.len() as f64 / 2.0;
        let (x, middle) = (label.x * CELL_SIZE, -label.y * CELL_SIZE);
        let face = Face {
            bold: label.bold,
            italic: label.italic,
            colour: label.color.unwrap_or(FOREGROUND),
        };
        let mut width: f64 = 0.0;
        for (i, text) in lines.into_iter().enumerate() {
            let top = middle - half_height + line_height * i as f64;
            if !text.is_empty()
                && let Some((item, wide)) = fonts.line(text, x, top, size, face)
            {
                items.push(item);
                width = width.max(wide);
            }
        }
        // why: the web app's lines, an eighth of the point size and never under a world pixel. They go on the whole block, not on each line of text.
        let thick = (size / 16.0).max(1.0);
        let Rgb(r, g, b) = face.colour;
        let ink = colour(u32::from_be_bytes([0, r, g, b]), 1.0);
        let rules = [
            label.strikethrough.then_some(middle),
            label.underline.then_some(middle + half_height - thick),
        ];
        for at in rules.into_iter().flatten() {
            if let Some(bounds) = rect(x, at - thick / 2.0, x + width, at + thick / 2.0) {
                items.push(Item {
                    bounds,
                    shape: Shape::Fill(PathBuilder::from_rect(bounds), ink),
                });
            }
        }
        reach.extend(rect(
            x,
            middle - half_height,
            x + width,
            middle + half_height,
        ));
    }
    reach
}

fn decode(image: &PictureImage) -> Option<Pixmap> {
    let cells = picture_size(image);
    if cells.width * cells.height * PICTURE_PIXELS_PER_CELL * PICTURE_PIXELS_PER_CELL > MAX_PIXELS {
        return None;
    }
    let format = match image.kind() {
        PictureType::Bmp => image::ImageFormat::Bmp,
        PictureType::Gif => image::ImageFormat::Gif,
        PictureType::Jpeg => image::ImageFormat::Jpeg,
        PictureType::Png => image::ImageFormat::Png,
    };
    let decoded = image::load_from_memory_with_format(&picture_bytes(image)?, format)
        .ok()?
        .into_rgba8();
    let mut pixmap = Pixmap::new(decoded.width(), decoded.height())?;
    for (to, from) in pixmap.pixels_mut().iter_mut().zip(decoded.pixels()) {
        let [r, g, b, a] = from.0;
        *to = ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Some(pixmap)
}

/// The box that stands for a picture that cannot be read, as large as its name.
fn unreadable(fonts: &Fonts, name: &str, x: f64, y: f64, items: &mut Vec<Item>) -> Option<Rect> {
    let name: String = name.chars().take(MAX_NAME).collect();
    let size = CELL_SIZE / 2.0;
    let padding = CELL_SIZE / 4.0;
    let face = Face {
        bold: false,
        italic: false,
        colour: MUTED,
    };
    let (text, width) = fonts.line(&name, x + padding, y + padding, size, face)?;
    let height = CELL_SIZE.max(size * LINE_HEIGHT + padding * 2.0);
    let outer = rect(x, y, x + width + padding * 2.0, y + height)?;
    // why: the border lies just inside the box, as the window's does.
    let inner = outer.inset(0.5, 0.5)?;
    let Rgb(r, g, b) = MUTED;
    items.push(Item {
        bounds: outer,
        shape: Shape::Stroke(
            PathBuilder::from_rect(inner),
            colour(u32::from_be_bytes([0, r, g, b]), 1.0),
            stroke(1.0, LineCap::Butt, LineJoin::Miter),
        ),
    });
    items.push(text);
    Some(outer)
}

/// The pictures of the map, later ones over earlier ones, and where each reaches.
pub(super) fn pictures(fonts: &Fonts, scene: &MapScene, items: &mut Vec<Item>) -> Vec<Rect> {
    let mut reach = Vec::new();
    for picture in &scene.pictures {
        let (x, y) = (picture.x * CELL_SIZE, -picture.y * CELL_SIZE);
        let Some(pixmap) = decode(&picture.image) else {
            reach.extend(unreadable(fonts, picture.image.name(), x, y, items));
            continue;
        };
        let (width, height) = (picture.width * CELL_SIZE, picture.height * CELL_SIZE);
        if let Some(bounds) = rect(x, y, x + width, y + height) {
            items.push(Item {
                bounds,
                shape: Shape::Picture(pixmap),
            });
            reach.push(bounds);
        }
    }
    reach
}
