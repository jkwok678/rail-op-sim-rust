use std::sync::Arc;

use super::*;
use crate::map::picture_files::{png_file, png_file_with};
use crate::map::pictures::{PictureImage, create_picture_image};

const MB: usize = 1024 * 1024;

fn image(name: &str, width: i32, height: i32) -> Arc<PictureImage> {
    Arc::new(create_picture_image(name, &png_file(width, height)).unwrap())
}

/// 2 cells by 1.
fn wide() -> Arc<PictureImage> {
    image("wide", 32, 16)
}

/// 1.5 cells by 0.5, so that its middle is not in the middle of a cell.
fn small() -> Arc<PictureImage> {
    image("small", 24, 8)
}

fn damaged() -> Arc<PictureImage> {
    image("damaged", 0, 0)
}

fn large(seed: u8) -> Arc<PictureImage> {
    let bytes = png_file_with(16, 16, seed, 2 * MB);
    Arc::new(create_picture_image(&format!("large{seed}"), &bytes).unwrap())
}

/// Four cells by two, from (0, 0).
fn four_by_two() -> MapArea {
    area(0, 0, 3, 1)
}

fn put(map: &mut RailMap, image: &Arc<PictureImage>, x: f64, y: f64) {
    map.add_picture(Arc::clone(image), x, y).unwrap();
}

fn placed(map: &RailMap) -> Vec<(String, f64, f64)> {
    map.pictures()
        .map(|(_, p)| (p.image().name().to_owned(), p.location_x(), p.location_y()))
        .collect()
}

fn places(piece: &MapPiece) -> Vec<(usize, f64, f64)> {
    piece
        .contents
        .pictures
        .iter()
        .flat_map(|p| &p.places)
        .map(|p| (p.image, p.x, p.y))
        .collect()
}

fn image_names(images: &[Arc<PictureImage>]) -> Vec<&str> {
    images.iter().map(|i| i.name()).collect()
}

fn is_taken(area: MapArea, x: f64, y: f64, image: &Arc<PictureImage>) -> bool {
    let mut map = new_map();
    put(&mut map, image, x, y);
    let count = count_pieces(&map, area, None);
    let copied = places(&copy_area(&map, area, false)).len();
    delete_area(&mut map, area);
    let deleted = 1 - map.pictures().count();
    assert_eq!((copied, deleted), (count, count));
    count == 1
}

#[test]
fn a_picture_is_taken_only_when_wholly_inside() {
    for (x, y, taken) in [
        (-0.5, 1.5, true),
        (1.5, 0.5, true),
        (-0.5625, 1.0, false),
        (1.5625, 1.0, false),
        (0.0, 1.5625, false),
        (0.0, 0.4375, false),
    ] {
        assert_eq!(is_taken(four_by_two(), x, y, &wide()), taken, "{x},{y}");
    }
    assert!(!is_taken(area(0, 0, 0, 0), -0.5, 0.5, &wide()));
}

#[test]
fn a_picture_of_unreadable_size_counts_as_its_corner() {
    assert!(is_taken(four_by_two(), 3.4, 0.0, &damaged()));
    assert!(!is_taken(four_by_two(), 3.5, 0.0, &damaged()));
    assert!(is_taken(area(4, 0, 4, 1), 3.5, 0.0, &damaged()));
}

#[test]
fn a_picture_is_not_counted_where_a_cut_takes_it_from() {
    let mut map = new_map();
    put(&mut map, &wide(), 0.0, 1.0);
    let ten = area(0, 0, 9, 9);
    assert_eq!(count_pieces(&map, ten, Some(four_by_two())), 0);
    assert_eq!(count_pieces(&map, ten, None), 1);
}

#[test]
fn copies_only_the_images_of_the_pictures_inside_each_once() {
    let mut map = new_map();
    let (small, wide) = (small(), wide());
    put(&mut map, &damaged(), 9.0, 9.0);
    put(&mut map, &small, 0.0, 1.0);
    put(&mut map, &wide, 0.0, 1.0);
    put(&mut map, &small, 1.0, 1.0);
    let piece = copy_area(&map, four_by_two(), false);
    let images = &piece.contents.pictures.as_ref().unwrap().images;
    assert_eq!(image_names(images), ["small", "wide"]);
    assert!(Arc::ptr_eq(&images[0], &small));
    assert_eq!(
        places(&piece),
        [(0, 0.0, 1.0), (1, 0.0, 1.0), (0, 1.0, 1.0)]
    );
}

#[test]
fn leaves_pictures_out_of_a_piece_that_has_none() {
    let mut map = new_map();
    put(&mut map, &wide(), 9.0, 9.0);
    assert!(
        copy_area(&map, four_by_two(), false)
            .contents
            .pictures
            .is_none()
    );
}

#[test]
fn replaces_a_picture_wholly_under_the_piece() {
    let mut map = new_map();
    straight(&mut map, 0, 0);
    put(&mut map, &wide(), 10.0, 1.0);
    put(&mut map, &wide(), 13.0, 1.0);
    let piece = copy_area(&map, four_by_two(), false);
    place_piece(&mut map, &piece, (10, 0)).unwrap();
    assert_eq!(placed(&map), [("wide".to_owned(), 13.0, 1.0)]);
    assert!(map.has_track_at(10, 0));
}

#[test]
fn moves_with_the_track_and_undoes_in_one_step() {
    let mut map = new_map();
    straight(&mut map, 0, 0);
    put(&mut map, &wide(), 0.25, 1.0);
    put(&mut map, &wide(), 3.0, 1.0);
    let before = map.to_serialized();
    let piece = copy_area(&map, four_by_two(), true);
    let (result, record) = map.recording(|map| move_area(map, four_by_two(), (1, 1), &piece));
    result.unwrap();
    assert_eq!(
        placed(&map),
        [
            ("wide".to_owned(), 3.0, 1.0),
            ("wide".to_owned(), 1.25, 2.0)
        ]
    );
    assert!(map.has_track_at(1, 1));
    let after = map.to_serialized();
    let again = map.put_back(record);
    assert_eq!(map.to_serialized(), before);
    map.put_back(again);
    assert_eq!(map.to_serialized(), after);
}

/// Cells 4 by 2, with the picture's middle at (0.75, 0.75) from the bottom left cell.
fn small_piece() -> MapPiece {
    let mut map = new_map();
    put(&mut map, &small(), 0.0, 1.0);
    copy_area(&map, four_by_two(), false)
}

#[test]
fn a_turn_takes_the_middle_of_a_picture_and_does_not_turn_it() {
    for (turn, x, y) in [
        (Turn::Mirror, 2.25, 0.75),
        (Turn::Flip, 0.75, 0.25),
        (Turn::Half, 2.25, 0.25),
        (Turn::Right, 0.75, 2.25),
        (Turn::Left, 0.25, 0.75),
    ] {
        let turned = turn_piece(&small_piece(), turn);
        assert_eq!(places(&turned), [(0, x - 0.75, y + 0.25)], "{turn:?}");
    }
}

#[test]
fn a_picture_comes_back_after_turning_back() {
    for &turn in Turn::ALL {
        let times = match turn {
            Turn::Left | Turn::Right => 4,
            Turn::Mirror | Turn::Flip | Turn::Half => 2,
        };
        let turned = (0..times).fold(small_piece(), |piece, _| turn_piece(&piece, turn));
        assert_eq!(turned, small_piece());
    }
}

/// A piece of one track and one picture.
fn piece_with(seed: u8) -> MapPiece {
    let mut map = new_map();
    straight(&mut map, 0, 0);
    put(&mut map, &large(seed), -0.5, 0.5);
    copy_area(&map, four_by_two(), false)
}

fn full_map() -> RailMap {
    let mut map = new_map();
    for seed in 0..5 {
        put(&mut map, &large(seed), 9.5 + f64::from(seed), 0.5);
    }
    straight(&mut map, 0, 0);
    map
}

#[test]
fn refuses_a_piece_over_the_limit_and_changes_nothing() {
    let mut map = full_map();
    let before = map.to_serialized();
    let piece = piece_with(5);
    let (result, record) = map.recording(|map| place_piece(map, &piece, (0, 0)));
    let said = result.unwrap_err().to_string();
    assert!(
        said.contains("The picture “large5” takes the railway over 10 MB"),
        "{said}"
    );
    assert!(record.is_empty());
    assert_eq!(map.to_serialized(), before);
}

#[test]
fn takes_a_piece_whose_pictures_the_railway_has_or_that_replaces_them() {
    let mut map = full_map();
    place_piece(&mut map, &piece_with(4), (0, 0)).unwrap();
    assert_eq!(map.pictures().count(), 6);
    assert_eq!(map.picture_images().len(), 5);

    let mut map = full_map();
    place_piece(&mut map, &piece_with(5), (11, 0)).unwrap();
    assert_eq!(image_names(&map.picture_images()), ["large0", "large5"]);
}

#[test]
fn the_limit_never_stops_a_move() {
    let mut map = full_map();
    let from = area(10, 0, 14, 0);
    let piece = copy_area(&map, from, true);
    move_area(&mut map, from, (12, 3), &piece).unwrap();
    let at: Vec<_> = placed(&map).into_iter().map(|(_, x, y)| (x, y)).collect();
    assert_eq!(at, [11.5, 12.5, 13.5, 14.5, 15.5].map(|x| (x, 3.5)));
}
