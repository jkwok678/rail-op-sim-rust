//! Steps that labels and pictures can keep to.

/// why: the choices RailOS gives, in its own pixels, sixteen to a cell.
pub const PIXEL_STEPS: [u8; 5] = [1, 2, 4, 8, 16];

/// `value` and `origin` are in cells; `origin` is one place on the grid of steps.
pub fn snap_to_step(_value: f64, _step: Option<u8>, _origin: f64) -> f64 {
    unreachable!("not written yet")
}
