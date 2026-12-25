//! Generated sessions, and what must hold of every one.

mod command_logs;
mod determinism;
mod disrupted_session;
mod harness;
mod interlocking;
mod operations;
mod railways;
mod resumed_session;
mod signaller;
mod view_changes;

use std::env;
use std::fmt::Debug;

use proptest::prelude::*;
use proptest::strategy::ValueTree as _;
use proptest::test_runner::TestRunner;

/// Settings for a property that is tried `few` times.
///
/// why: `PROPTEST_CASES=5000 cargo test -p rail-sim scenarios` searches longer without editing the tests.
pub(crate) fn cases(few: u32) -> ProptestConfig {
    let mut config = ProptestConfig {
        // why: the default gives up long before a session of 60 operations is as short as it can be.
        max_shrink_iters: 20_000,
        ..ProptestConfig::default()
    };
    if env::var_os("PROPTEST_CASES").is_none() {
        config.cases = few;
    }
    config
}

/// The same cases every time, for a test of how much the random play reaches.
fn samples<T: Debug>(strategy: &impl Strategy<Value = T>, count: usize) -> Vec<T> {
    let mut runner = TestRunner::deterministic();
    let mut sample = || strategy.new_tree(&mut runner).unwrap().current();
    (0..count).map(|_| sample()).collect()
}
