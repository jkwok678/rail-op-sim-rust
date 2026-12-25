//! The track art: parsing the rect-only SVGs and baking them to pixels.

use std::{error::Error, fmt};

include!(concat!(env!("OUT_DIR"), "/art_files.rs"));

const RAIL_FILL: Rgb = Rgb(0x00, 0x00, 0x00);
const PLATFORM_FILL: Rgb = Rgb(0xcc, 0xcc, 0xcc);
/// why: bounds a malformed file, as the art is 16 or 24 pixels square.
const MAX_SIDE: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// The theme colours that replace the art's own; every other fill stays literal,
/// so signals and bridges stay legible on either theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub rail: Rgb,
    pub platform: Rgb,
}

impl Palette {
    fn apply(self, fill: Rgb) -> Rgb {
        match fill {
            RAIL_FILL => self.rail,
            PLATFORM_FILL => self.platform,
            other => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtError {
    pub file: String,
    pub kind: ArtErrorKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArtErrorKind {
    Missing,
    NoSvgRoot,
    Unclosed,
    UnexpectedElement(String),
    BadViewBox,
    BadNumber(&'static str),
    BadFill(String),
}

impl fmt::Display for ArtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "art file {}: ", self.file)?;
        match &self.kind {
            ArtErrorKind::Missing => write!(f, "no such file"),
            ArtErrorKind::NoSvgRoot => write!(f, "no <svg> element found"),
            ArtErrorKind::Unclosed => write!(f, "the file ends early"),
            ArtErrorKind::UnexpectedElement(name) => write!(f, "unexpected element <{name}>"),
            ArtErrorKind::BadViewBox => write!(f, "bad viewBox"),
            ArtErrorKind::BadNumber(name) => write!(f, "bad number in {name}"),
            ArtErrorKind::BadFill(fill) => write!(f, "bad fill {fill}"),
        }
    }
}

impl Error for ArtError {}

/// One art file as the pixels it was drawn with; `None` is transparent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    width: u32,
    height: u32,
    pixels: Vec<Option<Rgb>>,
}

impl Sprite {
    pub fn parse(file: &str, svg: &str) -> Result<Self, ArtError> {
        parse(svg).map_err(|kind| ArtError {
            file: file.to_owned(),
            kind,
        })
    }

    /// why: mirrors the cell in its track's own line, as RailOS does, so the
    /// track lands on itself.
    pub fn flipped(&self, lie: TrackLie) -> Self {
        let (width, height) = (self.width, self.height);
        // why: the diagonals swap the axes, which only a square can take.
        let square = width == height;
        let mut pixels = Vec::with_capacity(self.pixels.len());
        for y in 0..height {
            for x in 0..width {
                pixels.push(match lie {
                    TrackLie::Level => self.pixel(x, height - 1 - y),
                    TrackLie::Upright => self.pixel(width - 1 - x, y),
                    TrackLie::LeftUpDiagonal if square => self.pixel(y, x),
                    TrackLie::RightUpDiagonal if square => {
                        self.pixel(width - 1 - y, height - 1 - x)
                    }
                    TrackLie::LeftUpDiagonal | TrackLie::RightUpDiagonal => self.pixel(x, y),
                });
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    /// The same shape with every fill replaced by one colour.
    pub fn tinted(&self, colour: Rgb) -> Self {
        Self {
            width: self.width,
            height: self.height,
            pixels: self.pixels.iter().map(|p| p.and(Some(colour))).collect(),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<Rgb> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = usize::try_from(y * self.width + x).ok()?;
        self.pixels.get(index).copied().flatten()
    }

    /// BGRA with straight alpha, as GPUI paints it. Growing is nearest-neighbour,
    /// which keeps edges hard. Shrinking averages, so that a one pixel line
    /// cannot fall between samples and vanish.
    pub fn bake(&self, width: u32, height: u32, palette: Palette) -> Vec<u8> {
        let columns = spans(self.width, width);
        let rows = spans(self.height, height);
        let mut out = Vec::new();
        for row in &rows {
            for column in &columns {
                out.extend_from_slice(&self.sample(column, row, palette));
            }
        }
        out
    }

    fn sample(&self, column: &Span, row: &Span, palette: Palette) -> [u8; 4] {
        let (mut red, mut green, mut blue, mut covered, mut total) = (0u64, 0u64, 0u64, 0u64, 0u64);
        for &(y, high) in row {
            for &(x, wide) in column {
                let weight = high * wide;
                total += weight;
                if let Some(fill) = self.pixel(x, y) {
                    let Rgb(r, g, b) = palette.apply(fill);
                    red += u64::from(r) * weight;
                    green += u64::from(g) * weight;
                    blue += u64::from(b) * weight;
                    covered += weight;
                }
            }
        }
        if covered == 0 || total == 0 {
            return [0; 4];
        }
        let mean =
            |sum: u64, count: u64| u8::try_from((sum + count / 2) / count).unwrap_or(u8::MAX);
        [
            mean(blue, covered),
            mean(green, covered),
            mean(red, covered),
            mean(covered * 255, total),
        ]
    }
}

/// The source pixels behind one destination pixel, each with its weight.
type Span = Vec<(u32, u64)>;

fn spans(source: u32, target: u32) -> Vec<Span> {
    let (from, to) = (u64::from(source), u64::from(target));
    (0..to)
        .map(|i| {
            if to >= from {
                let nearest = (2 * i + 1) * from / (2 * to);
                return vec![(u32::try_from(nearest).unwrap_or(0), 1)];
            }
            // why: in units of 1/target of a source pixel, so the overlaps are whole numbers.
            let (start, end) = (i * from, (i + 1) * from);
            (start / to..end.div_ceil(to))
                .map(|s| {
                    let overlap = end.min((s + 1) * to) - start.max(s * to);
                    (u32::try_from(s).unwrap_or(0), overlap)
                })
                .collect()
        })
        .collect()
}

fn parse(svg: &str) -> Result<Sprite, ArtErrorKind> {
    let mut tags = svg.split('<');
    if !tags.next().is_some_and(|before| before.trim().is_empty()) {
        return Err(ArtErrorKind::NoSvgRoot);
    }
    let root = tags
        .next()
        .and_then(|tag| tag.strip_prefix("svg "))
        .ok_or(ArtErrorKind::NoSvgRoot)?;
    let view_box = attribute(root, "viewBox").ok_or(ArtErrorKind::BadViewBox)?;
    let mut numbers = view_box.split_whitespace().map(str::parse::<u32>);
    let (Some(Ok(0)), Some(Ok(0)), Some(Ok(width)), Some(Ok(height)), None) = (
        numbers.next(),
        numbers.next(),
        numbers.next(),
        numbers.next(),
        numbers.next(),
    ) else {
        return Err(ArtErrorKind::BadViewBox);
    };
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(ArtErrorKind::BadViewBox);
    }

    let area = usize::try_from(width * height).map_err(|_| ArtErrorKind::BadViewBox)?;
    let row = usize::try_from(width).map_err(|_| ArtErrorKind::BadViewBox)?;
    let mut pixels = vec![None; area];
    for tag in tags {
        if tag.trim_end() == "/svg>" {
            return Ok(Sprite {
                width,
                height,
                pixels,
            });
        }
        let Some(rect) = tag.strip_prefix("rect ") else {
            let name = tag
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .unwrap_or_default();
            return Err(ArtErrorKind::UnexpectedElement(name.to_owned()));
        };
        if !rect.trim_end().ends_with("/>") {
            return Err(ArtErrorKind::Unclosed);
        }
        let x = number(rect, "x", Some(0))?;
        let y = number(rect, "y", Some(0))?;
        let wide = number(rect, "width", None)?;
        let high = number(rect, "height", None)?;
        let fill = match attribute(rect, "fill") {
            // why: the web app's canvas draws neither, so both are transparent.
            None | Some("none") => continue,
            Some(text) => colour(text).ok_or_else(|| ArtErrorKind::BadFill(text.to_owned()))?,
        };
        let columns = (x.min(width), x.saturating_add(wide).min(width));
        for line in y.min(height)..y.saturating_add(high).min(height) {
            let start = usize::try_from(line).unwrap_or(0) * row;
            let from = start + usize::try_from(columns.0).unwrap_or(0);
            let to = start + usize::try_from(columns.1).unwrap_or(0);
            if let Some(run) = pixels.get_mut(from..to) {
                run.fill(Some(fill));
            }
        }
    }
    Err(ArtErrorKind::Unclosed)
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some((before, after)) = rest.split_once("=\"") {
        let (value, tail) = after.split_once('"')?;
        if before.split_whitespace().next_back() == Some(name) {
            return Some(value);
        }
        rest = tail;
    }
    None
}

fn number(tag: &str, name: &'static str, default: Option<u32>) -> Result<u32, ArtErrorKind> {
    match attribute(tag, name) {
        Some(text) => text.parse().ok(),
        None => default,
    }
    .ok_or(ArtErrorKind::BadNumber(name))
}

fn colour(text: &str) -> Option<Rgb> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some(Rgb(r, g, b))
}

/// How the track lies in a signal's cell, which decides how the signal is
/// flipped to the other side of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackLie {
    Level,
    Upright,
    LeftUpDiagonal,
    RightUpDiagonal,
}

/// `None` for any art that is not a signal's, which has no side.
pub fn signal_track_lie(file: &str) -> Option<TrackLie> {
    let rest = file
        .strip_prefix("signal")
        .or_else(|| file.strip_prefix("shunt"))?;
    // why: the longer of two that start alike comes first.
    [
        ("LeftUp", TrackLie::LeftUpDiagonal),
        ("LeftDown", TrackLie::RightUpDiagonal),
        ("RightUp", TrackLie::RightUpDiagonal),
        ("RightDown", TrackLie::LeftUpDiagonal),
        ("Left", TrackLie::Level),
        ("Right", TrackLie::Level),
        ("Up", TrackLie::Upright),
        ("Down", TrackLie::Upright),
    ]
    .iter()
    .find_map(|&(direction, lie)| rest.starts_with(direction).then_some(lie))
}

/// An index into the library, cheap enough to keep one in every cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArtId(u16);

#[derive(Debug)]
pub struct ArtLibrary {
    /// why: in file name order, as the build script writes them, so a name is found by bisection.
    sprites: Vec<(&'static str, Sprite)>,
}

impl ArtLibrary {
    pub fn load() -> Result<Self, ArtError> {
        let sprites = ART_FILES
            .iter()
            .map(|&(name, svg)| Ok((name, Sprite::parse(name, svg)?)))
            .collect::<Result<_, ArtError>>()?;
        Ok(Self { sprites })
    }

    pub fn len(&self) -> usize {
        self.sprites.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    pub fn id(&self, file: &str) -> Result<ArtId, ArtError> {
        self.sprites
            .binary_search_by_key(&file, |&(name, _)| name)
            .ok()
            .and_then(|index| u16::try_from(index).ok())
            .map(ArtId)
            .ok_or_else(|| ArtError {
                file: file.to_owned(),
                kind: ArtErrorKind::Missing,
            })
    }

    /// The file the art came from.
    pub fn name(&self, id: ArtId) -> Option<&'static str> {
        self.sprites.get(usize::from(id.0)).map(|&(name, _)| name)
    }

    pub fn sprite(&self, id: ArtId) -> Option<&Sprite> {
        self.sprites
            .get(usize::from(id.0))
            .map(|(_, sprite)| sprite)
    }
}

#[cfg(test)]
mod tests;
