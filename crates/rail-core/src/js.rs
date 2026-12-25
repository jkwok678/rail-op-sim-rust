//! Numbers as JavaScript rounds and prints them.

/// why: from here up an `f64` has no fraction left to round.
const ALL_WHOLE: f64 = 4_503_599_627_370_496.0;

/// `Math.round`: the nearest whole number, halves going towards positive infinity.
///
/// why: `(x + 0.5).floor()` rounds the sum first, which is wrong just under a half
/// and for large odd numbers.
pub fn round(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= ALL_WHOLE {
        return x;
    }
    let below = x.floor();
    let nearest = if x - below >= 0.5 { below + 1.0 } else { below };
    // why: JavaScript keeps the sign of a number that rounds to zero.
    if nearest == 0.0 {
        0.0_f64.copysign(x)
    } else {
        nearest
    }
}

/// `String(n)` for a number.
pub fn number_to_string(n: f64) -> String {
    ryu_js::Buffer::new().format(n).to_owned()
}

#[cfg(test)]
mod tests;
