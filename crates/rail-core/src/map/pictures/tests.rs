use std::sync::Arc;

use serde::Deserialize;

use super::*;
use crate::map::picture_files::png_file_with;
use crate::yaml;

const FIRST: [(PictureType, &[u8]); 4] = [
    (PictureType::Bmp, &[0x42, 0x4d]),
    (PictureType::Gif, &[0x47, 0x49, 0x46, 0x38, 0x39, 0x61]),
    (PictureType::Jpeg, &[0xff, 0xd8, 0xff, 0xe0]),
    (
        PictureType::Png,
        &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
    ),
];
const SVG: &[u8] = b"<svg onload=\"alert(1)\"/>";

fn png_of(name: &str, size: usize, seed: u8) -> PictureImage {
    create_picture_image(name, &png_file_with(1, 1, seed, size)).unwrap()
}

fn png(name: &str) -> PictureImage {
    png_of(name, 34, 0)
}

/// `size` decoded bytes, without the check that making one properly does.
fn forged(name: &str, size: usize) -> PictureImage {
    let data = format!("iVBORw0KGgoA{}", "A".repeat(size.div_ceil(3) * 4 - 12));
    PictureImage::new(name, PictureType::Png, data)
}

fn problem(image: &PictureImage) -> String {
    picture_problem(image).unwrap()
}

#[test]
fn tells_each_type_by_its_bytes() {
    for (kind, first) in FIRST {
        let image = create_picture_image("a.txt", first).unwrap();
        assert_eq!((image.name(), image.kind()), ("a.txt", kind));
        assert_eq!(picture_bytes(&image).unwrap(), first);
        assert_eq!(picture_problem(&image), None);
    }
}

#[test]
fn keeps_every_byte_of_a_large_picture() {
    let mut bytes = png_file_with(1, 1, 0, 100_001);
    for (i, byte) in bytes.iter_mut().enumerate().skip(9) {
        *byte = i.to_le_bytes()[0];
    }
    let image = create_picture_image("a", &bytes).unwrap();
    assert_eq!(picture_bytes(&image).unwrap(), bytes);
}

#[test]
fn refuses_what_is_not_a_picture_by_name() {
    for bytes in [SVG, b""] {
        assert_eq!(
            create_picture_image("logo.png", bytes)
                .unwrap_err()
                .to_string(),
            "The picture “logo.png” is not a BMP, GIF, JPEG or PNG image."
        );
    }
}

#[test]
fn takes_2_mb_and_not_a_byte_more() {
    let most = png_of("a", 2 * MB, 0);
    assert_eq!(picture_bytes(&most).unwrap().len(), 2 * MB);
    assert_eq!(picture_problem(&most), None);
    let over = create_picture_image("big.png", &png_file_with(1, 1, 0, 2 * MB + 1));
    assert!(
        over.unwrap_err()
            .0
            .contains("“big.png” is larger than 2 MB")
    );
}

#[test]
fn holds_10_mb() {
    let images: Vec<_> = (0..5).map(|seed| png_of("a", 2 * MB, seed)).collect();
    assert_eq!(picture_total_problem(&images), None);
    let last = png_of("last.png", 34, 9);
    let said = picture_total_problem(images.iter().chain([&last])).unwrap();
    assert!(
        said.contains("“last.png” takes the railway over 10 MB"),
        "{said}"
    );
}

#[test]
fn refuses_a_bad_image_from_a_file() {
    assert!(problem(&forged("big.png", 2 * MB + 1)).contains("“big.png” is larger than 2 MB"));
    let svg = PictureImage::new("x.png", PictureType::Png, "PHN2ZyBvbmxvYWQ9");
    assert!(problem(&svg).contains("“x.png” is not a BMP, GIF, JPEG or PNG image"));
    let gif = create_picture_image("x", FIRST[1].1).unwrap();
    let liar = PictureImage::new("x", PictureType::Png, gif.data());
    assert!(problem(&liar).contains("“x” says it is image/png, but it is image/gif"));
    for data in ["iVBORw0KGgo<", "", "iVBORw0KGg=A", "iVBOR"] {
        let damaged = PictureImage::new("x", PictureType::Png, data);
        assert_eq!(problem(&damaged), "The data of the picture “x” is damaged.");
    }
}

#[derive(Debug, Deserialize)]
struct File {
    #[serde(rename = "pictures")]
    _pictures: SerializedPictures,
}

#[test]
fn refuses_a_type_it_does_not_know() {
    let text =
        "pictures:\n  images:\n    - {name: x, type: image/svg+xml, data: AAAA}\n  places: []\n";
    let said = yaml::from_str::<File>(text).unwrap_err().to_string();
    assert!(said.starts_with("pictures.images.0.type: "), "{said}");
}

#[test]
fn writes_each_image_once_under_the_names_the_file_uses() {
    let shared = Arc::new(create_picture_image("a", FIRST[0].1).unwrap());
    let other = Arc::new(create_picture_image("b", FIRST[1].1).unwrap());
    let mut pictures = vec![
        Picture::new(Arc::clone(&shared), 0.0, 0.0),
        Picture::new(Arc::clone(&other), 3.0, 3.0),
        Picture::new(Arc::clone(&shared), 0.0, 0.0),
    ];
    pictures[2].move_to(1.25, -2.5);

    let saved = serialize_pictures(&pictures);
    assert_eq!(images_of(&pictures), saved.images);
    let text = yaml::to_string(&saved).unwrap();
    assert_eq!(
        text,
        "images:\n  - name: a\n    type: image/bmp\n    data: Qk0=\n  - name: b\n    type: image/gif\n    data: R0lGODlh\nplaces:\n  - image: 0\n    x: 0\n    y: 0\n  - image: 1\n    x: 3\n    y: 3\n  - image: 0\n    x: 1.25\n    y: -2.5\n"
    );
    assert_eq!(yaml::from_str::<SerializedPictures>(&text).unwrap(), saved);
}

#[test]
fn takes_images_of_the_same_bytes_as_one() {
    let first = Arc::new(png("a"));
    let renamed = Arc::new(png("b"));
    let different = Arc::new(png_of("a", 34, 1));
    assert!(is_same_image(&first, &renamed));
    assert!(!is_same_image(&first, &different));
    let distinct = distinct_images([&first, &renamed, &different, &first]);
    assert_eq!(distinct, [first, different]);
}
