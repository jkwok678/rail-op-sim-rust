//! Pictures drawn behind the track, and the images they share.

use std::sync::{Arc, OnceLock};

use base64::Engine as _;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde::{Deserialize, Serialize};

use super::picture_size::PictureSize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureType {
    #[serde(rename = "image/bmp")]
    Bmp,
    #[serde(rename = "image/gif")]
    Gif,
    #[serde(rename = "image/jpeg")]
    Jpeg,
    #[serde(rename = "image/png")]
    Png,
}

impl PictureType {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Bmp => "image/bmp",
            Self::Gif => "image/gif",
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
        }
    }

    fn first_bytes(self) -> &'static [u8] {
        match self {
            Self::Bmp => b"BM",
            Self::Gif => b"GIF8",
            Self::Jpeg => &[0xff, 0xd8, 0xff],
            Self::Png => &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
        }
    }
}

/// why: never changed once made, so a map, its undo history and a save can share
/// one of up to 2 MB.
#[derive(Debug, Serialize, Deserialize)]
pub struct PictureImage {
    name: String,
    #[serde(rename = "type")]
    kind: PictureType,
    /// why: base64, because a railway file is JSON or YAML text.
    data: String,
    #[serde(skip)]
    size: OnceLock<PictureSize>,
}

impl PartialEq for PictureImage {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.kind == other.kind && self.data == other.data
    }
}

impl PictureImage {
    /// Takes the parts as a file gives them, unchecked: see [`picture_problem`].
    pub fn new(name: impl Into<String>, kind: PictureType, data: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind,
            data: data.into(),
            size: OnceLock::new(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> PictureType {
        self.kind
    }

    /// The bytes of the file, in base64.
    pub fn data(&self) -> &str {
        &self.data
    }

    pub(super) fn known_size(&self) -> &OnceLock<PictureSize> {
        &self.size
    }
}

/// why: `image` is an index into the images, so one used ten times is written once.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SerializedPicturePlace {
    pub image: usize,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SerializedPictures {
    pub images: Vec<Arc<PictureImage>>,
    pub places: Vec<SerializedPicturePlace>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidPictureError(pub String);

/// why: the position is that of the top left corner, in the cell coordinates
/// labels use. A whole number is the middle of a cell, so the corner of cell
/// (0, 0) is at (-0.5, 0.5).
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    image: Arc<PictureImage>,
    x: f64,
    y: f64,
}

impl Picture {
    pub fn new(image: Arc<PictureImage>, x: f64, y: f64) -> Self {
        Self { image, x, y }
    }

    pub fn image(&self) -> &Arc<PictureImage> {
        &self.image
    }

    pub fn location_x(&self) -> f64 {
        self.x
    }

    pub fn location_y(&self) -> f64 {
        self.y
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        self.x = x;
        self.y = y;
    }
}

/// why: a file picked twice makes two objects, and may have been renamed in between.
pub fn is_same_image(a: &PictureImage, b: &PictureImage) -> bool {
    std::ptr::eq(a, b) || (a.kind == b.kind && a.data == b.data)
}

const MB: usize = 1024 * 1024;
const MAX_PICTURE_MB: usize = 2;
const MAX_RAILWAY_PICTURES_MB: usize = 10;

const TYPES: [PictureType; 4] = [
    PictureType::Bmp,
    PictureType::Gif,
    PictureType::Jpeg,
    PictureType::Png,
];

/// why: enough base64 for the longest of the first bytes, so 2 MB is not decoded
/// to read eight.
const FIRST_CHARACTERS: usize = 12;

/// why: as forgiving as the browser's `atob` about padding and spare bits.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// why: the name of a file proves nothing, and an SVG can carry scripts and links.
fn type_of_bytes(bytes: &[u8]) -> Option<PictureType> {
    TYPES
        .into_iter()
        .find(|kind| bytes.starts_with(kind.first_bytes()))
}

fn is_base64(data: &str) -> bool {
    let body = data
        .strip_suffix("==")
        .or_else(|| data.strip_suffix('='))
        .unwrap_or(data);
    !body.is_empty()
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

/// The file the image holds, or `None` if its data is not base64.
pub fn picture_bytes(image: &PictureImage) -> Option<Vec<u8>> {
    BASE64.decode(&image.data).ok()
}

/// why: in quarters of a byte's text, so data of an odd length needs no fractions.
fn is_longer_than(data_length: usize, padding: usize, bytes: usize) -> bool {
    data_length.saturating_mul(3) > (bytes + padding).saturating_mul(4)
}

fn padding(data: &str) -> usize {
    if data.ends_with("==") {
        2
    } else {
        usize::from(data.ends_with('='))
    }
}

fn byte_length(data: &str) -> usize {
    (data.len() / 4 * 3).saturating_sub(padding(data))
}

fn too_large(name: &str) -> String {
    format!("The picture “{name}” is larger than {MAX_PICTURE_MB} MB, the most one picture can be.")
}

fn wrong_type(name: &str) -> String {
    format!("The picture “{name}” is not a BMP, GIF, JPEG or PNG image.")
}

/// why: the size is judged before the text is searched, so a huge file is refused
/// at once.
pub fn picture_problem(image: &PictureImage) -> Option<String> {
    let PictureImage {
        name, kind, data, ..
    } = image;
    if is_longer_than(data.len(), padding(data), MAX_PICTURE_MB * MB) {
        return Some(too_large(name));
    }
    if !data.len().is_multiple_of(4) || !is_base64(data) {
        return Some(format!("The data of the picture “{name}” is damaged."));
    }
    let start = data.get(..FIRST_CHARACTERS).unwrap_or(data);
    let Some(found) = BASE64
        .decode(start)
        .ok()
        .and_then(|bytes| type_of_bytes(&bytes))
    else {
        return Some(wrong_type(name));
    };
    (found != *kind).then(|| {
        format!(
            "The picture “{name}” says it is {}, but it is {}.",
            kind.mime(),
            found.mime()
        )
    })
}

pub fn picture_total_problem<'a>(
    images: impl IntoIterator<Item = &'a PictureImage>,
) -> Option<String> {
    let mut total = 0_usize;
    for image in images {
        total = total.saturating_add(byte_length(&image.data));
        if total > MAX_RAILWAY_PICTURES_MB * MB {
            return Some(format!(
                "The picture “{}” takes the railway over {MAX_RAILWAY_PICTURES_MB} MB of pictures, the most it can hold.",
                image.name
            ));
        }
    }
    None
}

/// why: a piece from another map holds its own copy of an image this map may
/// already have.
pub fn distinct_images<'a>(
    images: impl IntoIterator<Item = &'a Arc<PictureImage>>,
) -> Vec<Arc<PictureImage>> {
    let mut distinct: Vec<Arc<PictureImage>> = Vec::new();
    for image in images {
        if !distinct.iter().any(|other| is_same_image(other, image)) {
            distinct.push(Arc::clone(image));
        }
    }
    distinct
}

/// why: the only way from a file the user picks to a picture on the map.
pub fn create_picture_image(name: &str, bytes: &[u8]) -> Result<PictureImage, InvalidPictureError> {
    if bytes.len() > MAX_PICTURE_MB * MB {
        return Err(InvalidPictureError(too_large(name)));
    }
    let kind = type_of_bytes(bytes).ok_or_else(|| InvalidPictureError(wrong_type(name)))?;
    Ok(PictureImage::new(name, kind, BASE64.encode(bytes)))
}

fn position_of(images: &[Arc<PictureImage>], image: &Arc<PictureImage>) -> Option<usize> {
    images.iter().position(|other| Arc::ptr_eq(other, image))
}

/// why: an image leaves with its last picture, so a save drops it, while the
/// undo history still holds it.
pub fn images_of<'a>(pictures: impl IntoIterator<Item = &'a Picture>) -> Vec<Arc<PictureImage>> {
    let mut images = Vec::new();
    for picture in pictures {
        if position_of(&images, &picture.image).is_none() {
            images.push(Arc::clone(&picture.image));
        }
    }
    images
}

pub fn serialize_pictures<'a>(
    pictures: impl IntoIterator<Item = &'a Picture>,
) -> SerializedPictures {
    let mut images = Vec::new();
    let mut places = Vec::new();
    for picture in pictures {
        let image = position_of(&images, &picture.image).unwrap_or_else(|| {
            images.push(Arc::clone(&picture.image));
            images.len() - 1
        });
        places.push(SerializedPicturePlace {
            image,
            x: picture.x,
            y: picture.y,
        });
    }
    SerializedPictures { images, places }
}

#[cfg(test)]
mod tests;
