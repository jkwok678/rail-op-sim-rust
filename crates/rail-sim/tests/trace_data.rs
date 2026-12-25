//! The saved state, commands and results of the recorded sessions, read into our types and written back.

#![cfg(test)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use rail_core::map::RailMap;
use rail_core::timetable::parse_timetable;
use rail_sim::chances::Chances;
use rail_sim::context::Reader;
use rail_sim::graph::build_graph;
use rail_sim::service_index::index_services;
use rail_sim::snapshot::parse_engine_snapshot;
use rail_sim::types::{CommandResult, SimCommand};
use rail_sim::view::{ViewChangeTracker, apply_view_changes, build_view};
use rail_sim::view_types::SimView;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

fn trace_files() -> Vec<PathBuf> {
    let traces = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../traces");
    let mut files: Vec<PathBuf> = fs::read_dir(traces)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "gz"))
        .collect();
    files.sort();
    files
}

fn read_trace(file: &Path) -> Value {
    let text = std::io::read_to_string(GzDecoder::new(File::open(file).unwrap())).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Where two values first differ. Numbers are the same when their bits are, so -0 is not 0.
fn difference(found: &Value, expected: &Value, path: &str) -> Option<String> {
    let differ = || Some(format!("{path}: {found} is not {expected}"));
    match (found, expected) {
        (Value::Number(a), Value::Number(b)) => {
            let bits = |n: &serde_json::Number| n.as_f64().map(f64::to_bits);
            if bits(a) == bits(b) { None } else { differ() }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(i, (a, b))| difference(a, b, &format!("{path}[{i}]"))),
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
            b.iter().find_map(|(key, b)| match a.get(key) {
                Some(a) => difference(a, b, &format!("{path}.{key}")),
                None => Some(format!("{path}.{key} is missing")),
            })
        }
        (Value::Object(a), Value::Object(b)) => {
            let names = |o: &serde_json::Map<String, Value>| o.keys().cloned().collect::<Vec<_>>();
            Some(format!("{path}: {:?} is not {:?}", names(a), names(b)))
        }
        _ if found == expected => None,
        _ => differ(),
    }
}

fn check_written<T: Serialize>(read: &T, expected: &Value, path: &str) {
    let written = serde_json::to_value(read).unwrap();
    if let Some(difference) = difference(&written, expected, path) {
        panic!("{difference}");
    }
}

fn check<T: DeserializeOwned + Serialize>(expected: &Value, path: &str) {
    let read: T = serde_json::from_value(expected.clone())
        .unwrap_or_else(|error| panic!("{path}: {error} in {expected}"));
    check_written(&read, expected, path);
}

fn check_snapshot(expected: &Value, path: &str) {
    let read = parse_engine_snapshot(expected).unwrap_or_else(|error| panic!("{path}: {error}"));
    check_written(&read, expected, path);
}

#[test]
fn every_trace_reads_and_writes_the_same() {
    let files = trace_files();
    assert!(files.len() > 50);
    let (mut snapshots, mut commands) = (0, 0);
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let trace = read_trace(&file);
        check::<Chances>(&trace["options"]["chances"], &format!("{name} chances"));
        if let Some(snapshot) = trace["options"].get("snapshot") {
            check_snapshot(snapshot, &format!("{name} options"));
            snapshots += 1;
        }
        for checkpoint in trace["checkpoints"].as_array().unwrap() {
            let path = format!("{name} after {}", checkpoint["after"]);
            check_snapshot(&checkpoint["snapshot"], &path);
            check::<SimView>(&checkpoint["view"], &format!("{path} view"));
            snapshots += 1;
        }
        for (i, step) in trace["steps"].as_array().unwrap().iter().enumerate() {
            if let Some(command) = step.get("cmd") {
                let mut command = command.clone();
                // why: TypeScript may leave it out or say false, which mean the same.
                if command["lock"] == false {
                    command.as_object_mut().unwrap().remove("lock");
                }
                check::<SimCommand>(&command, &format!("{name} step {i} cmd"));
                check::<CommandResult>(&step["result"], &format!("{name} step {i} result"));
                commands += 1;
            }
        }
    }
    assert!(snapshots > 400, "{snapshots}");
    assert!(commands > 1000, "{commands}");
}

#[test]
fn every_checkpoint_builds_its_view_and_the_changes_to_the_next() {
    for file in trace_files() {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let trace = read_trace(&file);
        let map = RailMap::from_yaml(&trace["railway"].to_string()).unwrap();
        let graph = build_graph(&map);
        let services = index_services(&parse_timetable(trace["timetable"].clone()).unwrap());
        let mut last: Option<(ViewChangeTracker, SimView)> = None;
        for checkpoint in trace["checkpoints"].as_array().unwrap() {
            let path = format!("{name} after {} view", checkpoint["after"]);
            let snapshot = parse_engine_snapshot(&checkpoint["snapshot"]).unwrap();
            let reader = Reader {
                graph: &graph,
                state: &snapshot.state,
                services: &services,
            };
            let view = build_view(reader, &snapshot.max_lateness);
            check_written(&view, &checkpoint["view"], &path);

            if let Some((tracker, seen)) = &mut last {
                apply_view_changes(seen, tracker.drain(reader, &snapshot.max_lateness));
                assert_eq!(*seen, view, "{path} from changes");
                let still = serde_json::to_value(tracker.drain(reader, &snapshot.max_lateness));
                let mut still: Vec<String> = still
                    .unwrap()
                    .as_object()
                    .unwrap()
                    .keys()
                    .cloned()
                    .collect();
                // why: another crate in the build may have JSON objects keep their own order.
                still.sort();
                assert_eq!(
                    still,
                    ["counters", "message", "run", "speed", "time", "trains"]
                );
            }
            last.get_or_insert_with(|| {
                let tracker = ViewChangeTracker::new(reader, &snapshot.max_lateness);
                (tracker, view)
            });
        }
    }
}

#[test]
fn a_difference_is_noticed() {
    let differ = |a: &str, b: &str| {
        let read = |text| serde_json::from_str::<Value>(text).unwrap();
        difference(&read(a), &read(b), "").is_some()
    };
    assert!(!differ(r#"{"a":[1.0]}"#, r#"{"a":[1]}"#));
    assert!(differ("0", "-0"));
    assert!(differ("0", "null"));
    assert!(differ(r#"{"a":1}"#, r#"{"a":1,"b":null}"#));
    assert!(differ("[1]", "[1,1]"));
}
