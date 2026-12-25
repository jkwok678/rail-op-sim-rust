//! References and the headcodes at their ends.

use indexmap::{IndexMap, IndexSet};

use super::text::split_tail;
use super::types::ServiceRef;

/// The four characters the train carries.
pub fn headcode_of(reference: &str) -> &str {
    split_tail(reference, 4).1
}

/// why: the last four characters are the headcode, so a clash is settled in the
/// prefix. A caller naming thousands of services keeps `next_prefix`, so that
/// each clash starts from the last prefix tried instead of from the first.
pub fn unique_ref(
    reference: &str,
    taken: &IndexSet<ServiceRef>,
    next_prefix: &mut IndexMap<ServiceRef, usize>,
) -> ServiceRef {
    if !taken.contains(reference) {
        return reference.to_owned();
    }
    let mut n = next_prefix.get(reference).copied().unwrap_or(2);
    loop {
        // why: four digits and a dash would push out the first character of the headcode.
        let prefix = if n < 1000 {
            format!("{n}-")
        } else {
            n.to_string()
        };
        let kept = split_tail(reference, 8_usize.saturating_sub(prefix.len())).1;
        let candidate = format!("{prefix}{kept}");
        n += 1;
        if !taken.contains(&candidate) {
            next_prefix.insert(reference.to_owned(), n);
            return candidate;
        }
    }
}
