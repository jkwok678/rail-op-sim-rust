use super::*;

fn cells(columns: u32, rows: u32) -> CellRect {
    CellRect {
        left: -0.5,
        bottom: 0.5 - f64::from(rows),
        right: f64::from(columns) - 0.5,
        top: 0.5,
    }
}

fn size(pixels_per_cell: u32, width: u32, height: u32) -> ImageSize {
    ImageSize {
        pixels_per_cell,
        width,
        height,
    }
}

#[test]
fn draws_at_the_usual_scale_up_to_the_limit() {
    assert_eq!(image_size(cells(112, 50)), Some(size(32, 3584, 1600)));
    assert_eq!(
        image_size(cells(512, 1)),
        Some(size(32, MAX_IMAGE_SIDE, 32))
    );
    assert_eq!(
        image_size(cells(1, 512)),
        Some(size(32, 32, MAX_IMAGE_SIDE))
    );
}

#[test]
fn halves_the_scale_one_cell_past_the_limit() {
    for (columns, rows) in [(513, 1), (1, 513)] {
        let expected = size(16, columns * 16, rows * 16);
        assert_eq!(image_size(cells(columns, rows)), Some(expected));
    }
}

#[test]
fn is_none_only_when_even_the_smaller_scale_is_too_big() {
    assert_eq!(image_size(cells(1024, 1)).unwrap().width, MAX_IMAGE_SIDE);
    assert_eq!(image_size(cells(1025, 1)), None);
    assert_eq!(image_size(cells(1, 1025)), None);
}

#[test]
fn leaves_whole_cells_alone() {
    assert_eq!(grow_to_cells(cells(3, 2)), cells(3, 2));
}

#[test]
fn grows_each_side_to_the_next_cell_edge() {
    let rect = CellRect {
        left: -17.0 / 32.0,
        top: 49.0 / 32.0,
        right: 50.5 / 32.0,
        bottom: -16.1 / 32.0,
    };
    let grown = CellRect {
        left: -1.5,
        top: 2.5,
        right: 2.5,
        bottom: -1.5,
    };
    assert_eq!(grow_to_cells(rect), grown);
}

fn tile(x: u32, y: u32, width: u32, height: u32) -> ImageTile {
    ImageTile {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn is_one_tile_for_a_small_image() {
    assert_eq!(image_tiles(2048, 64), [tile(0, 0, 2048, 64)]);
}

#[test]
fn cuts_the_last_row_and_column_short() {
    assert_eq!(
        image_tiles(3584, 2080),
        [
            tile(0, 0, 2048, 2048),
            tile(2048, 0, 1536, 2048),
            tile(0, 2048, 2048, 32),
            tile(2048, 2048, 1536, 32),
        ]
    );
}
