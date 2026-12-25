use serde_json::{Value, json};

use super::*;
use crate::context::testing::{Bench, empty_state, row};
use crate::fixtures::{cell, line};
use crate::graph::NodeId;
use crate::types::{Departure, Failure, LogLevel, RouteKind};

fn lines(count: usize) -> Vec<LogLine> {
    (0..count)
        .map(|i| LogLine {
            time: i as f64,
            level: LogLevel::Info,
            text: format!("line {i}"),
            screen: None,
        })
        .collect()
}

fn saved(track: &str) -> EngineSnapshot {
    let state = empty_state(&row(track));
    take_snapshot(&state, &[], &MaxLateness::default(), false)
}

#[test]
fn reads_back_what_it_wrote() {
    let snapshot = saved("X-Y-X");
    let value = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(parse_engine_snapshot(value), Ok(snapshot));
}

#[test]
fn keeps_only_the_newest_log_lines_and_says_so() {
    let state = Bench::new("X-X").state;
    let take =
        |count, before| take_snapshot(&state, &lines(count), &MaxLateness::default(), before);
    let cut = take(SNAPSHOT_LOG_LIMIT + 5, false);
    assert_eq!(cut.log.len(), SNAPSHOT_LOG_LIMIT);
    assert_eq!(cut.log[0].text, "line 5");
    assert_eq!(cut.log.last().unwrap().text, "line 2004");
    assert!(cut.log_cut);
    assert!(!take(SNAPSHOT_LOG_LIMIT, false).log_cut);
    assert!(take(10, true).log_cut);
}

#[test]
fn refuses_a_snapshot_of_another_railway() {
    let graph = row("X-Y-X");
    assert_eq!(check_snapshot_fits(&graph, &saved("X-Y-X")), Ok(()));
    let refused = Err(InvalidSnapshotError::DifferentRailway);
    assert_eq!(check_snapshot_fits(&graph, &saved("X-Y--X")), refused);

    let failed_at = |node| {
        let mut snapshot = saved("X-Y-X");
        snapshot.state.failures.push(Failure {
            node: NodeId(node),
            failed_at: 0.0,
            repair_at: 1.0,
        });
        check_snapshot_fits(&graph, &snapshot)
    };
    assert_eq!(failed_at(2), Ok(()));
    assert_eq!(failed_at(0), refused);
    assert_eq!(failed_at(999), refused);

    let mut departed = saved("X-Y-X");
    departed.state.departures.push(Departure {
        exit: NodeId(5),
        clears_at: [0.0; 3],
    });
    assert_eq!(check_snapshot_fits(&graph, &departed), refused);

    let mut called_on = saved("X-Y-X");
    called_on.state.calling_on_signals.push(NodeId(5));
    assert_eq!(check_snapshot_fits(&graph, &called_on), refused);
    assert_eq!(
        InvalidSnapshotError::DifferentRailway.to_string(),
        "The saved session belongs to a different railway."
    );
}

#[test]
fn refuses_data_that_is_not_a_snapshot() {
    let error = parse_engine_snapshot(json!({"state": {"time": "soon"}})).unwrap_err();
    let text = error.to_string();
    assert!(
        text.starts_with("The saved session is not usable. state.time: "),
        "{text}"
    );
}

/// Every object in a value, by the path to it.
fn objects(value: &Value, path: String, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            found.push(path.clone());
            for (name, field) in fields {
                objects(field, format!("{path}/{name}"), found);
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                objects(item, format!("{path}/{i}"), found);
            }
        }
        _ => {}
    }
}

#[test]
fn a_missing_field_is_refused_wherever_it_is() {
    let mut snapshot = saved("X-Y-X");
    snapshot
        .state
        .trains
        .push(crate::context::testing::train(1));
    let whole = serde_json::to_value(&snapshot).unwrap();
    let mut paths = Vec::new();
    objects(&whole, String::new(), &mut paths);
    assert!(paths.len() > 5);
    for path in paths {
        let names: Vec<String> = whole
            .pointer(&path)
            .and_then(Value::as_object)
            .unwrap()
            .keys()
            .cloned()
            .collect();
        for name in names {
            let mut part = whole.clone();
            part.pointer_mut(&path)
                .and_then(Value::as_object_mut)
                .unwrap()
                .remove(&name);
            assert!(parse_engine_snapshot(part).is_err(), "{path}/{name}");
        }
    }
}

fn refusal(change: impl FnOnce(&mut SimState)) -> Option<String> {
    let mut bench = Bench::on(&line("X->->->->-X"));
    bench.set(2, 4, RouteKind::Preferred);
    bench.put_train(cell(6, 0), cell(7, 0));
    change(&mut bench.state);
    let snapshot = take_snapshot(&bench.state, &[], &MaxLateness::default(), false);
    check_snapshot_fits(&bench.graph, &snapshot)
        .err()
        .map(|error| error.to_string())
}

type Change = fn(&mut SimState);

#[test]
fn refuses_what_no_session_holds() {
    assert_eq!(refusal(|_| {}), None);
    let train = |state: &mut SimState| state.trains.iter().next().unwrap().clone();
    let cases: [(&str, Change); 12] = [
        ("A train is on no track.", |s| {
            s.trains.iter_mut().for_each(|t| t.segs.clear());
        }),
        ("A train is on track that does not join up.", |s| {
            s.trains.iter_mut().for_each(|t| t.segs.reverse());
        }),
        ("A train is on track that does not join up.", |s| {
            s.trains.iter_mut().for_each(|t| t.segs[0].exit = 4);
        }),
        ("A route is over track that does not join up.", |s| {
            s.routes[0].segs.reverse();
        }),
        ("Two routes are set over the same track.", |s| {
            let copy = s.routes[0].clone();
            s.routes.push(copy);
        }),
        ("The clock is part way through more than a step.", |s| {
            s.carry = 2.0;
        }),
        ("The clock is part way through more than a step.", |s| {
            s.carry = f64::NAN;
        }),
        ("The clock speed is not one there is.", |s| s.speed = 1e9),
        ("A time is not a time.", |s| s.time = f64::INFINITY),
        ("A train is past the end of its track.", |s| {
            s.trains.iter_mut().for_each(|t| t.front_m = 1e9);
        }),
        ("A train has a number that no train has.", |s| {
            s.trains.iter_mut().for_each(|t| t.brake_rate = 0.0);
        }),
        ("A train has a number that has not been given out.", |s| {
            s.next_train_id = 1;
        }),
    ];
    for (reason, change) in cases {
        let said = format!("The saved session is not usable. {reason}");
        assert_eq!(refusal(change), Some(said));
    }
    assert_eq!(
        refusal(|s| {
            let copy = train(s);
            s.trains.push(copy);
        }),
        Some("The saved session is not usable. Two trains have the same number.".to_owned())
    );
}
