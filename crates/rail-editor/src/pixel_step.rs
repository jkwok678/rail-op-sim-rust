//! Steps that labels and pictures can keep to.

use rail_core::map::picture_size::PICTURE_PIXELS_PER_CELL;

/// why: the choices RailOS gives, in its own pixels, sixteen to a cell.
pub const PIXEL_STEPS: [u8; 5] = [1, 2, 4, 8, 16];

/// `value` and `origin` are in cells; `origin` is one place on the grid of steps.
pub fn snap_to_step(value: f64, step: Option<u8>, origin: f64) -> f64 {
    let Some(step) = step else { return value };
    let size = f64::from(step) / PICTURE_PIXELS_PER_CELL;
    // why: `round` takes halves away from zero, so the steps would not be even across the origin.
    ((value - origin) / size + 0.5).floor() * size + origin
}

#[cfg(test)]
mod tests;
