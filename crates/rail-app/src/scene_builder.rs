//! Lays out a railway's parts as a scene, in the web app's paint order.

use std::collections::BTreeMap;

use rail_core::{
    enums::ParapetType,
    map::{NamedRef, RailMap, picture_size::picture_size},
    track::TrackData,
};

use crate::{
    art::{ArtId, Rgb},
    piece_art::{PieceArt, PieceFlags},
    scene::{MapScene, SceneCell, SceneLabel, ScenePicture, SceneTrack},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece<'a> {
    pub x: i32,
    pub y: i32,
    pub data: &'a TrackData,
    pub flags: PieceFlags,
}

/// A named location or a concourse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub named: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parapet {
    pub x: i32,
    pub y: i32,
    pub parapet: ParapetType,
}

/// A label as the map file holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Text<'a> {
    pub x: f64,
    pub y: f64,
    pub text: &'a str,
    /// why: a file names fonts that not every system has, so all of them draw in
    /// the bundled one and this is not used.
    pub family: &'a str,
    pub point_size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// A CSS colour, or `None` to follow the theme.
    pub color: Option<&'a str>,
}

/// The railway's parts. Named locations and concourses come in their map's order.
pub fn build<'a>(
    art: &PieceArt,
    pieces: impl IntoIterator<Item = Piece<'a>>,
    named_locations: impl IntoIterator<Item = Place>,
    concourses: impl IntoIterator<Item = Place>,
    parapets: impl IntoIterator<Item = Parapet>,
    texts: impl IntoIterator<Item = Text<'a>>,
) -> MapScene {
    let mut tracks = Vec::new();
    let mut fittings = Vec::new();
    // why: the places are within their own lists until those are joined.
    let mut occupied = BTreeMap::new();
    for Piece { x, y, data, flags } in pieces {
        let layers = art.track(data, flags);
        let cell = |art: ArtId| SceneCell { x, y, art };
        let base = layers.base.map(|_| tracks.len());
        tracks.extend(layers.base.map(cell));
        fittings.extend(
            layers
                .layers()
                .skip(usize::from(layers.base.is_some()))
                .map(cell),
        );
        // why: the crossing is the top layer, so it went in last.
        let crossing = layers.crossing.and_then(|_| fittings.len().checked_sub(1));
        occupied.insert(
            (x, y),
            SceneTrack {
                base,
                crossing,
                kind: data.kind(),
                level_crossing: matches!(
                    data,
                    TrackData::Straight {
                        level_crossing: true,
                        ..
                    }
                ),
            },
        );
    }

    // why: a named location fills its cell, so under track it must not hide the line.
    let mut cells = Vec::new();
    let mut elements = Vec::new();
    for Place { x, y, named } in named_locations {
        let cell = SceneCell {
            x,
            y,
            art: art.named_location(named),
        };
        if occupied.contains_key(&(x, y)) {
            cells.push(cell);
        } else {
            elements.push(cell);
        }
    }
    elements.extend(
        concourses
            .into_iter()
            .map(|Place { x, y, named }| SceneCell {
                x,
                y,
                art: art.concourse(named),
            }),
    );
    elements.extend(
        parapets
            .into_iter()
            .filter_map(|Parapet { x, y, parapet }| {
                let art = art.parapet(parapet)?;
                Some(SceneCell { x, y, art })
            }),
    );
    let under = cells.len();
    let below_fittings = under + tracks.len() + elements.len();
    for track in occupied.values_mut() {
        track.base = track.base.map(|at| at + under);
        track.crossing = track.crossing.map(|at| at + below_fittings);
    }
    cells.append(&mut tracks);
    let above_track = cells.len();
    cells.append(&mut elements);
    cells.append(&mut fittings);

    MapScene {
        cells,
        labels: texts.into_iter().map(label).collect(),
        label_ids: Vec::new(),
        pictures: Vec::new(),
        above_track,
        headcodes: Vec::new(),
        tracks: occupied,
        home: None,
    }
}

/// The scene of a railway.
pub fn from_map(art: &PieceArt, map: &RailMap) -> MapScene {
    let pieces = map.tracks().map(|(id, track)| Piece {
        x: track.x,
        y: track.y,
        data: track.data(),
        flags: PieceFlags {
            named: map.is_named(NamedRef::Track(id)),
            linked: map.is_linked(id),
        },
    });
    let named_locations = map.named_locations().map(|(id, location)| Place {
        x: location.x,
        y: location.y,
        named: map.is_named(NamedRef::NamedLocation(id)),
    });
    let concourses = map.concourses().map(|(id, concourse)| Place {
        x: concourse.x,
        y: concourse.y,
        named: map.is_named(NamedRef::Concourse(id)),
    });
    let parapets = map.parapets().map(|(_, parapet)| Parapet {
        x: parapet.x,
        y: parapet.y,
        parapet: parapet.parapet_type,
    });
    let texts = map.texts().map(|(_, text)| {
        let font = text.font();
        Text {
            x: text.location_x(),
            y: text.location_y(),
            text: text.readable_text(),
            family: &font.family,
            point_size: font.point_size,
            bold: font.bold == Some(true),
            italic: font.italic == Some(true),
            underline: font.underline == Some(true),
            strikethrough: font.strikethrough == Some(true),
            color: font.color.as_deref(),
        }
    });
    let pictures = map
        .pictures()
        .map(|(id, picture)| {
            let size = picture_size(picture.image());
            ScenePicture {
                id,
                image: picture.image().clone(),
                x: picture.location_x(),
                y: picture.location_y(),
                width: size.width,
                height: size.height,
            }
        })
        .collect();
    MapScene {
        home: map.home(),
        label_ids: map.texts().map(|(id, _)| id).collect(),
        pictures,
        ..build(art, pieces, named_locations, concourses, parapets, texts)
    }
}

fn label(text: Text<'_>) -> SceneLabel {
    SceneLabel {
        x: text.x,
        y: text.y,
        text: text.text.to_owned(),
        point_size: text.point_size as f32,
        bold: text.bold,
        italic: text.italic,
        underline: text.underline,
        strikethrough: text.strikethrough,
        color: text.color.and_then(hex_colour),
    }
}

/// why: the importer and the colour picker only write hex, so another CSS form
/// keeps the theme's colour.
fn hex_colour(text: &str) -> Option<Rgb> {
    let hex = text.strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    match hex.len() {
        6 => Some(Rgb(r, g, b)),
        3 => {
            // why: each digit is doubled, so #f80 is #ff8800.
            let double = |nibble: u8| nibble * 17;
            Some(Rgb(double(g & 15), double(b >> 4), double(b & 15)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
