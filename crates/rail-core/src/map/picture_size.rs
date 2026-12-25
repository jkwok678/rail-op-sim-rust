//! How large a picture is on the grid, read from the header of its file.

use super::pictures::{PictureImage, PictureType, picture_bytes};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureSize {
    pub width: f64,
    pub height: f64,
}

/// why: RailOS draws a cell 16 pixels wide, and authors size their pictures for that.
pub const PICTURE_PIXELS_PER_CELL: f64 = 16.0;

fn array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..)?.first_chunk().copied()
}

const CHUNK_IHDR: [u8; 4] = *b"IHDR";

fn pixels(width: impl Into<f64>, height: impl Into<f64>) -> PictureSize {
    PictureSize {
        width: width.into(),
        height: height.into(),
    }
}

fn png_size(bytes: &[u8]) -> Option<PictureSize> {
    if array(bytes, 12)? != CHUNK_IHDR {
        return None;
    }
    Some(pixels(
        u32::from_be_bytes(array(bytes, 16)?),
        u32::from_be_bytes(array(bytes, 20)?),
    ))
}

fn gif_size(bytes: &[u8]) -> Option<PictureSize> {
    Some(pixels(
        u16::from_le_bytes(array(bytes, 6)?),
        u16::from_le_bytes(array(bytes, 8)?),
    ))
}

/// why: the header OS/2 used, the only one with sizes of two bytes.
const OLD_BMP_HEADER: u32 = 12;

fn bmp_size(bytes: &[u8]) -> Option<PictureSize> {
    if u32::from_le_bytes(array(bytes, 14)?) == OLD_BMP_HEADER {
        return Some(pixels(
            u16::from_le_bytes(array(bytes, 18)?),
            u16::from_le_bytes(array(bytes, 20)?),
        ));
    }
    // why: a height below zero only says that the rows run from the top.
    Some(pixels(
        i32::from_le_bytes(array(bytes, 18)?),
        i32::from_le_bytes(array(bytes, 22)?).unsigned_abs(),
    ))
}

/// why: these three lie among the frame markers, and hold tables instead of a size.
fn is_frame(marker: u8) -> bool {
    matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc)
}

/// why: these stand alone, with no length after them to skip by.
fn is_bare(marker: u8) -> bool {
    matches!(marker, 0x01 | 0xd0..=0xd8)
}

const START_OF_SCAN: u8 = 0xda;

/// why: the size comes after any number of other segments, and a photo may carry
/// a small copy of itself in one of them.
fn jpeg_size(bytes: &[u8]) -> Option<PictureSize> {
    let mut at = 2;
    loop {
        let [prefix, marker] = array(bytes, at)?;
        if prefix != 0xff {
            return None;
        }
        // why: any number of 0xff may stand before a marker.
        if marker == 0xff {
            at += 1;
        } else if is_bare(marker) {
            at += 2;
        } else if marker == START_OF_SCAN {
            return None;
        } else if is_frame(marker) {
            let height = u16::from_be_bytes(array(bytes, at + 5)?);
            let width = u16::from_be_bytes(array(bytes, at + 7)?);
            return Some(pixels(width, height));
        } else {
            at += 2 + usize::from(u16::from_be_bytes(array(bytes, at + 2)?));
        }
    }
}

/// why: a file cut short ends before its size does.
fn read_pixel_size(image: &PictureImage) -> Option<PictureSize> {
    let bytes = picture_bytes(image)?;
    let size = match image.kind() {
        PictureType::Bmp => bmp_size(&bytes),
        PictureType::Gif => gif_size(&bytes),
        PictureType::Jpeg => jpeg_size(&bytes),
        PictureType::Png => png_size(&bytes),
    }?;
    (size.width > 0.0 && size.height > 0.0).then_some(size)
}

/// why: a picture that cannot be read counts as its top left corner. One pixel,
/// as a bare point on the line between two cells would be in both.
const UNREADABLE: PictureSize = PictureSize {
    width: 1.0,
    height: 1.0,
};

/// The size in cells, the unit of a picture's position.
pub fn picture_size(image: &PictureImage) -> PictureSize {
    // why: a held piece asks at each cell the pointer crosses, and up to 2 MB is
    // decoded to answer.
    *image.known_size().get_or_init(|| {
        let PictureSize { width, height } = read_pixel_size(image).unwrap_or(UNREADABLE);
        PictureSize {
            width: width / PICTURE_PIXELS_PER_CELL,
            height: height / PICTURE_PIXELS_PER_CELL,
        }
    })
}

#[cfg(test)]
mod tests;
