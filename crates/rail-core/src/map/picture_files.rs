//! Headers of picture files, just long enough to say their type and size.

use super::pictures::PictureType;

/// `seed` and `size` fill what follows the header, to make a file differ or be large.
pub fn png_file_with(width: u32, height: u32, seed: u8, size: usize) -> Vec<u8> {
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend(13_u32.to_be_bytes());
    bytes.extend(b"IHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.push(seed);
    bytes.resize(size, 0);
    bytes
}

pub fn png_file(width: i32, height: i32) -> Vec<u8> {
    png_file_with(width.cast_unsigned(), height.cast_unsigned(), 0, 34)
}

pub fn gif_file(width: i32, height: i32) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend(&width.to_le_bytes()[..2]);
    bytes.extend(&height.to_le_bytes()[..2]);
    bytes.push(0);
    bytes
}

fn bmp_header() -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.resize(14, 0);
    bytes
}

pub fn bmp_file(width: i32, height: i32) -> Vec<u8> {
    let mut bytes = bmp_header();
    bytes.extend(40_u32.to_le_bytes());
    bytes.extend(width.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes
}

pub fn old_bmp_file(width: i32, height: i32) -> Vec<u8> {
    let mut bytes = bmp_header();
    bytes.extend(12_u32.to_le_bytes());
    bytes.extend(&width.to_le_bytes()[..2]);
    bytes.extend(&height.to_le_bytes()[..2]);
    bytes
}

fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
    let length = u16::try_from(body.len() + 2).unwrap();
    let mut bytes = vec![0xff, marker];
    bytes.extend(length.to_be_bytes());
    bytes.extend(body);
    bytes
}

/// `frame` is 0xc0 for a baseline file and 0xc2 for a progressive one.
fn jpeg_of(width: i32, height: i32, frame: u8) -> Vec<u8> {
    let sized = |width: i32, height: i32| {
        let mut body = vec![8];
        body.extend(&height.to_be_bytes()[2..]);
        body.extend(&width.to_be_bytes()[2..]);
        body.push(3);
        segment(frame, &body)
    };
    // why: a photo carries a small copy of itself, whose size is not the picture's.
    let mut small = b"Exif".to_vec();
    small.extend([0xff, 0xd8]);
    small.extend(sized(5, 5));
    let mut bytes = vec![0xff, 0xd8];
    bytes.extend(segment(0xe1, &small));
    bytes.extend(segment(0xc4, &[1, 2, 3, 4, 5, 6, 7, 8]));
    bytes.push(0xff);
    bytes.extend(sized(width, height));
    bytes.extend(segment(0xda, &[0]));
    bytes
}

pub fn jpeg_file(width: i32, height: i32) -> Vec<u8> {
    jpeg_of(width, height, 0xc0)
}

pub fn progressive_jpeg_file(width: i32, height: i32) -> Vec<u8> {
    jpeg_of(width, height, 0xc2)
}

pub type MakeFile = fn(i32, i32) -> Vec<u8>;

pub const FILES: [(&str, PictureType, MakeFile); 6] = [
    ("PNG", PictureType::Png, png_file),
    ("GIF", PictureType::Gif, gif_file),
    ("BMP", PictureType::Bmp, bmp_file),
    ("old BMP", PictureType::Bmp, old_bmp_file),
    ("JPEG", PictureType::Jpeg, jpeg_file),
    ("progressive JPEG", PictureType::Jpeg, progressive_jpeg_file),
];
