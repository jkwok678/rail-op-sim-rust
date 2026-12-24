//! Turned headcode plates. GPUI has no rotated text, so each plate is written as
//! an SVG of outlines, already turned, and rasterised at the exact device size.

use std::{fmt::Write as _, sync::Arc};

use gpui_kit::{DevicePixels, RenderImage, SvgRenderer, SvgSize, size};
use ttf_parser::{Face, OutlineBuilder};

use crate::{art::Rgb, camera::CELL_SIZE, fonts};

/// World pixels, in the web app's proportions.
const PLATE_HEIGHT: f64 = CELL_SIZE * 0.42;
const FONT_SIZE: f64 = CELL_SIZE * 0.36;
const PADDING: f64 = CELL_SIZE * 0.12;
/// why: the headcode font is monospaced, so its width is known without measuring.
const GLYPH_WIDTH: f64 = FONT_SIZE * 0.6;
/// why: half the height of a capital, which puts the text in the middle of the plate.
const BASELINE: f64 = FONT_SIZE * 0.365;
const TEXT_COLOUR: &str = "#0f172a";

/// Degrees in (-90, 90], which keeps a headcode in the right-way-up half-turn.
pub fn upright(degrees: f64) -> f64 {
    let turned = degrees.rem_euclid(180.0);
    if turned > 90.0 {
        turned - 180.0
    } else {
        turned
    }
}

/// An SVG of one plate, sized in device pixels and centred in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plate {
    pub svg: String,
    pub width: i32,
    pub height: i32,
}

/// `scale` is device pixels to the world pixel.
pub fn plate(text: &str, degrees: f64, fill: Rgb, scale: f64) -> Plate {
    let degrees = upright(degrees);
    let glyphs = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    let length = f64::from(glyphs) * GLYPH_WIDTH + PADDING;
    let (sin, cos) = degrees.to_radians().sin_cos();
    let extent = |along: f64, across: f64| {
        // why: a margin for anti-aliasing, and even so the centre falls on a pixel corner.
        let pixels = ((along.abs() + across.abs()) * scale / 2.0).ceil() as i32;
        (pixels + 1) * 2
    };
    let width = extent(length * cos, PLATE_HEIGHT * sin);
    let height = extent(length * sin, PLATE_HEIGHT * cos);

    let Rgb(r, g, b) = fill;
    let mut svg = String::new();
    // why: writing to a `String` cannot fail.
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">"##
    );
    let _ = write!(
        svg,
        r##"<g transform="translate({} {}) rotate({degrees}) scale({scale})">"##,
        width / 2,
        height / 2,
    );
    let _ = write!(
        svg,
        r##"<rect x="{}" y="{}" width="{length}" height="{PLATE_HEIGHT}" fill="#{r:02x}{g:02x}{b:02x}"/>"##,
        -length / 2.0,
        -PLATE_HEIGHT / 2.0,
    );
    if let Ok(font) = Face::parse(fonts::HEADCODE_FONT, 0) {
        let units = FONT_SIZE / f64::from(font.units_per_em());
        let _ = write!(svg, r##"<g fill="{TEXT_COLOUR}">"##);
        let mut x = -f64::from(glyphs) * GLYPH_WIDTH / 2.0;
        for character in text.chars() {
            let mut outline = Outline(String::new());
            let drawn = font
                .glyph_index(character)
                .and_then(|glyph| font.outline_glyph(glyph, &mut outline));
            if drawn.is_some() {
                // why: a glyph's +Y is up, and the SVG's is down.
                let _ = write!(
                    svg,
                    r##"<path transform="translate({x} {BASELINE}) scale({units} -{units})" d="{}"/>"##,
                    outline.0,
                );
            }
            x += GLYPH_WIDTH;
        }
        svg.push_str("</g>");
    }
    svg.push_str("</g></svg>");
    Plate { svg, width, height }
}

/// A glyph as SVG path data, in the font's units.
struct Outline(String);

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "M{x} {y}");
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "L{x} {y}");
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let _ = write!(self.0, "Q{x1} {y1} {x} {y}");
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let _ = write!(self.0, "C{x1} {y1} {x2} {y2} {x} {y}");
    }

    fn close(&mut self) {
        self.0.push('Z');
    }
}

/// `None` if the renderer refuses the SVG, which leaves the headcode undrawn.
pub fn rasterise(renderer: &SvgRenderer, plate: &Plate) -> Option<Arc<RenderImage>> {
    let parsed = renderer.parse_svg(plate.svg.as_bytes()).ok()?;
    let exact = size(DevicePixels(plate.width), DevicePixels(plate.height));
    renderer
        .render_parsed(&parsed, SvgSize::ExactSize(exact))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_directions_of_travel_stay_right_way_up() {
        let turned: Vec<f64> = (0..8).map(|i| upright(f64::from(i) * 45.0)).collect();
        assert_eq!(turned, [0.0, 45.0, 90.0, -45.0, 0.0, 45.0, 90.0, -45.0]);
        assert_eq!(upright(-90.0), 90.0);
        assert_eq!(upright(-135.0), 45.0);
    }

    #[test]
    fn the_picture_holds_the_turned_plate() {
        let level = plate("1A23", 0.0, Rgb(1, 2, 3), 2.0);
        let upright = plate("1A23", 90.0, Rgb(1, 2, 3), 2.0);
        assert_eq!((level.width, level.height), (upright.height, upright.width));
        assert!(level.width > level.height);
        let diagonal = plate("1A23", 45.0, Rgb(1, 2, 3), 2.0);
        assert_eq!(diagonal.width, diagonal.height);
        assert!(diagonal.width <= level.width && diagonal.height > level.height);
        assert!(level.svg.contains(r##"fill="#010203""##));
        assert!(diagonal.svg.contains("rotate(45"));
        for side in [level.width, level.height, diagonal.width] {
            assert_eq!(side % 2, 0);
        }
    }

    #[test]
    fn each_character_is_an_outline_from_the_bundled_font() {
        let font = Face::parse(fonts::HEADCODE_FONT, 0).unwrap();
        // why: the plate's width assumes this advance.
        let advance = font
            .glyph_hor_advance(font.glyph_index('M').unwrap())
            .unwrap();
        assert_eq!(
            f64::from(advance) / f64::from(font.units_per_em()) * FONT_SIZE,
            GLYPH_WIDTH
        );
        let svg = plate("1A <", 0.0, Rgb(0, 0, 0), 1.0).svg;
        assert_eq!(svg.matches("<path ").count(), 3);
        assert!(!svg.contains("<text"));
    }
}
