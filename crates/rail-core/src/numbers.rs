//! Numbers that come out the same on every computer, and as text.

/// The larger of two numbers that are not NaN.
///
/// why: `f64::max` may give either zero when the two differ in sign, and a saved number must not depend on which.
pub fn max(a: f64, b: f64) -> f64 {
    if a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/// The smaller of two numbers that are not NaN.
pub fn min(a: f64, b: f64) -> f64 {
    if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// A number as the user reads it, where zero has no sign.
pub fn to_text(n: f64) -> String {
    // why: adding zero turns -0 into 0.
    (n + 0.0).to_string()
}

#[cfg(test)]
mod tests;
