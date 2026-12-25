//! Cutting a reference as JavaScript's `slice` cuts it.

/// Splits off the last `units` UTF-16 units, or as many as there are.
///
/// why: a character outside the basic plane counts as two, and one that would be cut in half goes with the front.
pub(super) fn split_tail(text: &str, units: usize) -> (&str, &str) {
    let mut left = units;
    let mut at = text.len();
    for (i, c) in text.char_indices().rev() {
        match left.checked_sub(c.len_utf16()) {
            Some(rest) => left = rest,
            None => break,
        }
        at = i;
    }
    text.split_at(at)
}
