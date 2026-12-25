//! The random numbers of a session, the same for the same seed.

use crate::types::RandomState;

const WARM_UP: usize = 12;

fn next_word(state: &mut RandomState) -> u32 {
    let [a, b, c, counter] = *state;
    let word = a.wrapping_add(b).wrapping_add(counter);
    *state = [
        b ^ (b >> 9),
        c.wrapping_add(c << 3),
        c.rotate_left(21).wrapping_add(word),
        counter.wrapping_add(1),
    ];
    word
}

/// why: the first few numbers after a seed still look like the seed, so they are thrown away.
pub fn seed_random(seed: u32) -> RandomState {
    let mut state = [0x9e37_79b9, 0x243f_6a88, seed, 1];
    for _ in 0..WARM_UP {
        next_word(&mut state);
    }
    state
}

/// why: a whole number from 0 to `n - 1`, as RailOS `random(n)` gives. It is
/// built from 53 bits, as the rarest chance here is 1 in 360 million, and 32
/// bits would make that wrong by several percent.
pub fn random_below(state: &mut RandomState, n: f64) -> f64 {
    const TWO_26: f64 = 67_108_864.0;
    const TWO_53: f64 = 9_007_199_254_740_992.0;
    let high = f64::from(next_word(state) >> 5);
    let low = f64::from(next_word(state) >> 6);
    ((high * TWO_26 + low) / TWO_53 * n).floor()
}

/// One of a list, each as likely as the next. An empty list gives nothing, but still draws.
pub fn random_item<'a, T>(state: &mut RandomState, items: &'a [T]) -> Option<&'a T> {
    items.get(random_below(state, items.len() as f64) as usize)
}

#[cfg(test)]
mod tests;
