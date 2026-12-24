use std::sync::Arc;

use super::*;
use crate::map::picture_files::png_file_with;
use crate::map::pictures::{PictureImage, create_picture_image};

const MB: usize = 1024 * 1024;

fn png(name: &str, size: usize, seed: u8) -> Arc<PictureImage> {
    Arc::new(create_picture_image(name, &png_file_with(1, 1, seed, size)).unwrap())
}

fn small(name: &str, seed: u8) -> Arc<PictureImage> {
    png(name, 34, seed)
}

#[test]
fn stores_an_image_once_however_often_it_is_used() {
    let mut map = RailMap::new();
    map.add_picture(small("a", 0), 0.0, 0.0).unwrap();
    map.add_picture(small("a", 0), 1.25, -2.5).unwrap();
    map.add_picture(small("b", 1), 3.0, 3.0).unwrap();
    let pictures = map.to_serialized().pictures.unwrap();
    let names: Vec<_> = pictures.images.iter().map(|i| i.name()).collect();
    assert_eq!(names, ["a", "b"]);
    let places: Vec<_> = pictures
        .places
        .iter()
        .map(|p| (p.image, p.x, p.y))
        .collect();
    assert_eq!(places, [(0, 0.0, 0.0), (0, 1.25, -2.5), (1, 3.0, 3.0)]);
}

#[test]
fn saves_no_pictures_once_the_last_is_gone_or_the_map_is_cleared() {
    let mut map = RailMap::new();
    let before = map.to_serialized();
    let id = map.add_picture(small("a", 0), 0.0, 0.0).unwrap();
    assert!(map.delete_picture(id));
    assert!(!map.delete_picture(id));
    assert_eq!(map.to_serialized(), before);
    map.add_picture(small("a", 0), 0.0, 0.0).unwrap();
    map.clear_all();
    assert_eq!(map.pictures().count(), 0);
}

#[test]
fn holds_10_mb_counting_an_image_once() {
    let mut map = RailMap::new();
    for seed in 0..5 {
        let image = png(&seed.to_string(), 2 * MB, seed);
        map.add_picture(image, 0.0, 0.0).unwrap();
    }
    map.add_picture(png("again", 2 * MB, 4), 1.0, 1.0).unwrap();
    let error = map.add_picture(small("last.png", 9), 0.0, 0.0).unwrap_err();
    assert!(error.0.contains("“last.png” takes the railway over 10 MB"));
    assert_eq!(map.pictures().count(), 6);
}

#[test]
fn comes_back_from_the_file_as_it_was() {
    let mut map = RailMap::new();
    map.add_picture(small("b", 1), 3.0, 3.0).unwrap();
    let id = map.add_picture(small("a", 0), 9.0, 9.0).unwrap();
    assert!(map.move_picture(id, -0.5, 0.0625));
    let restored = RailMap::from_yaml(&map.to_yaml().unwrap()).unwrap();
    assert_eq!(restored.to_serialized(), map.to_serialized());
}

#[test]
fn leaves_no_trace_in_a_file_that_has_none() {
    let empty = RailMap::new();
    assert_eq!(
        empty.to_yaml().unwrap(),
        "version: 1\nimageSize: 16\ntracks: []\nnamedLocations: []\nconcourses: []\nparapets: []\ntexts: []\n"
    );
    let mut map = RailMap::new();
    map.add_picture(small("a", 0), 0.0, 0.0).unwrap();
    assert_eq!(
        map.to_serialized().without_pictures(),
        empty.to_serialized()
    );
}

#[test]
fn refuses_a_file_whose_place_has_no_image() {
    let mut map = RailMap::new();
    map.add_picture(small("a", 0), 0.0, 0.0).unwrap();
    let text = map.to_yaml().unwrap().replace("image: 0", "image: 1");
    assert_eq!(
        SerializedMap::parse(&text).unwrap_err().to_string(),
        "File is not a valid map. pictures.places.0.image: There is no such image."
    );
}

#[test]
fn accepts_files_at_both_limits_and_refuses_beyond() {
    let mut map = RailMap::new();
    for seed in 0..5 {
        map.add_picture(png("a", 2 * MB, seed), 0.0, 0.0).unwrap();
    }
    let mut data = map.to_serialized();
    let text = crate::yaml::to_string(&data).unwrap();
    assert!(SerializedMap::parse(&text).is_ok());

    let pictures = data.pictures.as_mut().unwrap();
    pictures.images.push(small("last.png", 9));
    let text = crate::yaml::to_string(&data).unwrap();
    let said = SerializedMap::parse(&text).unwrap_err().to_string();
    assert!(
        said.contains("pictures: The picture “last.png” takes the railway over 10 MB"),
        "{said}"
    );
}
