use super::{random_below, seed_random};

/// Written by Node 22: a seed, a limit, the first 12 draws and the state after them.
const FROM_NODE: &str = include_str!("node-draws.txt");

fn draw(seed: u32, n: f64, count: usize) -> Vec<f64> {
    let mut state = seed_random(seed);
    (0..count).map(|_| random_below(&mut state, n)).collect()
}

#[test]
fn agrees_with_node() {
    let mut count = 0;
    for line in FROM_NODE.lines() {
        let numbers: Vec<f64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
        let mut state = seed_random(numbers[0] as u32);
        for expected in &numbers[2..14] {
            assert_eq!(random_below(&mut state, numbers[1]), *expected, "{line}");
        }
        assert_eq!(state.map(f64::from), numbers[14..], "{line}");
        count += 1;
    }
    assert_eq!(count, 48);
}

#[test]
fn draws_repeat_for_one_seed_and_differ_for_the_next() {
    assert_eq!(draw(7, 1000.0, 20), draw(7, 1000.0, 20));
    assert_ne!(draw(7, 1000.0, 20), draw(8, 1000.0, 20));
}

#[test]
fn draws_are_whole_numbers_below_the_limit_evenly_spread() {
    let mut counts = [0; 10];
    for n in draw(1, 10.0, 100_000) {
        assert_eq!(n, n.trunc());
        counts[n as usize] += 1;
    }
    assert!(
        counts.iter().all(|c| (9_501..10_500).contains(c)),
        "{counts:?}"
    );
}

#[test]
fn json_carries_the_state_unchanged() {
    let mut state = seed_random(u32::MAX);
    for _ in 0..100 {
        random_below(&mut state, 5.0);
    }
    let text = serde_json::to_string(&state).unwrap();
    assert_eq!(serde_json::from_str::<[u32; 4]>(&text).unwrap(), state);
}
