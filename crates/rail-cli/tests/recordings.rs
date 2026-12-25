//! Every recorded session, played in the engine.

use std::fs;
use std::path::Path;

use rail_cli::replay;

/// why: each step's state, result and log must equal the TypeScript engine's to the last digit.
#[test]
fn the_engine_does_what_every_recording_says() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../traces");
    let files: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "gz"))
        .map(|path| path.to_str().unwrap().to_owned())
        .collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    assert!(files.len() > 100);
    assert_eq!(replay::command(&files), Some(true));
}
