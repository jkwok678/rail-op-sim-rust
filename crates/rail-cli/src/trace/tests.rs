use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::canonical::Canonical;
use crate::difference::first_difference;

fn committed() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "gz"))
        .collect();
    files.sort();
    files
}

/// Every checkpoint read into the engine's own types and digested again.
fn check(path: &str) {
    let trace = Trace::read(path).unwrap();
    trace.railway().unwrap();
    trace.timetable().unwrap();
    let mut canonical = Canonical::default();
    for checkpoint in &trace.checkpoints {
        let at = format!("{path} after step {}", checkpoint.after);
        let snapshot: EngineSnapshot = serde_json::from_value(checkpoint.snapshot.clone()).unwrap();
        let again = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(
            first_difference(&checkpoint.snapshot, &again, "snapshot"),
            None,
            "{at}"
        );
        let Some(step) = checkpoint.after.checked_sub(1) else {
            continue;
        };
        let log: Vec<LogLine> = serde_json::from_value(checkpoint.log.clone()).unwrap();
        // why: the trace does not say which of the lines came with the last step, only that they are the last ones.
        let found = (0..=log.len()).any(|before| {
            let digested = Digested {
                log_cut: snapshot.log_cut,
                max_lateness: &snapshot.max_lateness,
                new_log: &log[log.len() - before..],
                state: &snapshot.state,
            };
            canonical.digest(&digested).unwrap() == trace.steps[step].digest
        });
        assert!(found, "{at}: no digest matches");
    }
}

#[test]
fn every_checkpoint_gives_the_recorded_digest() {
    let files = committed();
    assert!(!files.is_empty());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    check(file.to_str().unwrap());
                }
            });
        }
    });
}

#[test]
fn a_file_that_is_no_trace_is_refused() {
    assert!(Trace::read("no-such-file").is_err());
    assert!(Trace::read(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).is_err());
}
