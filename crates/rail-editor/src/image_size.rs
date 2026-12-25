//! How large a saved image of the railway is, and the tiles it is drawn in.

/// why: browsers refuse a canvas longer than this on either side.
pub const MAX_IMAGE_SIDE: u32 = 16_384;
/// why: every graphics card can draw to a texture this big, and few can draw to one as big as the image.
const TILE_SIDE: u32 = 2048;
/// why: our usual scale, then the one RailOS uses, for a railway too big for ours.
const PIXELS_PER_CELL: [u32; 2] = [32, 16];

/// Edges in cells, +Y up, with a cell's centre on its whole coordinate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellRect {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    pub pixels_per_cell: u32,
    pub width: u32,
    pub height: u32,
}

/// In image pixels from the top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageTile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// why: a whole number of cells is a whole number of pixels at either scale, so nothing is blurred and no tile leaves a gap.
pub fn grow_to_cells(rect: CellRect) -> CellRect {
    let before = |n: f64| (n + 0.5).floor() - 0.5;
    let after = |n: f64| (n + 0.5).ceil() - 0.5;
    CellRect {
        left: before(rect.left),
        bottom: before(rect.bottom),
        right: after(rect.right),
        top: after(rect.top),
    }
}

/// Takes a rectangle of whole cells. `None` when the railway is too big at every scale.
pub fn image_size(rect: CellRect) -> Option<ImageSize> {
    let columns = rect.right - rect.left;
    let rows = rect.top - rect.bottom;
    let pixels_per_cell = PIXELS_PER_CELL
        .into_iter()
        .find(|&scale| columns.max(rows) * f64::from(scale) <= f64::from(MAX_IMAGE_SIDE))?;
    let pixels = |cells: f64| (cells * f64::from(pixels_per_cell)) as u32;
    Some(ImageSize {
        pixels_per_cell,
        width: pixels(columns),
        height: pixels(rows),
    })
}

pub fn image_tiles(width: u32, height: u32) -> Vec<ImageTile> {
    let starts = |length: u32| (0..length).step_by(TILE_SIDE as usize);
    starts(height)
        .flat_map(|y| {
            starts(width).map(move |x| ImageTile {
                x,
                y,
                width: TILE_SIDE.min(width - x),
                height: TILE_SIDE.min(height - y),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
