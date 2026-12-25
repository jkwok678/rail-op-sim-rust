use super::{PictureSize, picture_size};
use crate::map::picture_files::{FILES, bmp_file, jpeg_file, png_file};
use crate::map::pictures::create_picture_image;

fn size_of(bytes: &[u8]) -> PictureSize {
    picture_size(&create_picture_image("a", bytes).unwrap())
}

const ONE_PIXEL: PictureSize = PictureSize {
    width: 1.0 / 16.0,
    height: 1.0 / 16.0,
};

const WIDE: PictureSize = PictureSize {
    width: 40.0,
    height: 1.5,
};

#[test]
fn reads_each_format_in_cells_of_16_pixels() {
    for (name, kind, file) in FILES {
        let image = create_picture_image("a", &file(640, 24)).unwrap();
        assert_eq!(image.kind(), kind, "{name}");
        assert_eq!(picture_size(&image), WIDE, "{name}");
    }
}

#[test]
fn reads_a_bmp_whose_rows_run_from_the_top() {
    let expected = PictureSize {
        width: 2.0,
        height: 3.0,
    };
    assert_eq!(size_of(&bmp_file(32, -48)), expected);
}

#[test]
fn takes_a_file_cut_short_as_one_pixel() {
    for (name, _, file) in FILES {
        let bytes = file(640, 24);
        for length in 8..18 {
            // why: a few of the files are shorter than the longest cut.
            let cut = bytes.get(..length).unwrap_or(&bytes);
            let expected = if length >= 10 && bytes[0] == b'G' {
                WIDE
            } else {
                ONE_PIXEL
            };
            assert_eq!(size_of(cut), expected, "{name}, {length} bytes");
        }
    }
}

#[test]
fn passes_the_markers_in_a_jpeg_that_have_no_length() {
    let mut jpeg = jpeg_file(640, 24);
    jpeg.splice(2..2, [0xff, 0x01, 0xff, 0xd0, 0xff, 0xd7]);
    assert_eq!(size_of(&jpeg), WIDE);
}

#[test]
fn takes_a_file_of_no_size_as_one_pixel() {
    for (name, _, file) in FILES {
        assert_eq!(size_of(&file(0, 24)), ONE_PIXEL, "{name}");
        assert_eq!(size_of(&file(24, 0)), ONE_PIXEL, "{name}");
    }
}

#[test]
fn takes_a_damaged_header_as_one_pixel() {
    let mut png = png_file(32, 32);
    png[12] = 0;
    assert_eq!(size_of(&png), ONE_PIXEL);

    let mut lost_marker = jpeg_file(32, 32);
    lost_marker[5] = 1;
    assert_eq!(size_of(&lost_marker), ONE_PIXEL);

    let no_frame = [0xff, 0xd8, 0xff, 0xda, 0, 2, 0xff, 0xc0];
    assert_eq!(size_of(&no_frame), ONE_PIXEL);
}
