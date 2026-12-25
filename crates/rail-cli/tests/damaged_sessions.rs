//! A saved session damaged at random must be refused, or played without a panic or a hang.

// why: clippy lets a test unwrap and index only inside a test or a `cfg(test)` module.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::Path;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use rail_cli::trace::Trace;
    use rail_core::map::RailMap;
    use rail_core::timetable::Timetable;
    use rail_sim::engine::{Engine, EngineOptions};
    use rail_sim::snapshot::parse_engine_snapshot;
    use rail_sim::types::{SimCommand, TrainId};
    use serde_json::{Value, json};

    const CASES: u64 = 20_000;
    const LONGEST_CASE: Duration = Duration::from_secs(10);

    /// why: `splitmix64`, so a failing case is found again from its number.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        fn below(&mut self, limit: usize) -> usize {
            (self.next() % limit.max(1) as u64) as usize
        }
    }

    struct Session {
        name: String,
        map: RailMap,
        timetable: Timetable,
        snapshot: Value,
    }

    fn sessions() -> Vec<Session> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../traces");
        let mut files: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|kind| kind == "gz"))
            .map(|path| path.to_str().unwrap().to_owned())
            .collect();
        files.sort();
        let mut sessions = Vec::new();
        for path in files {
            // why: the two longest take most of the time to read, and one of them is enough.
            if path.ends_with("lea-valley-calm.json.gz") {
                continue;
            }
            let trace = Trace::read(&path).unwrap();
            // why: the checkpoints with the most going on have the most to damage.
            let richest = trace
                .checkpoints
                .iter()
                .max_by_key(|c| {
                    let count = |key| c.snapshot["state"][key].as_array().map_or(0, Vec::len);
                    10 * count("trains") + 5 * count("routes") + count("lockedRoutes")
                })
                .unwrap();
            sessions.push(Session {
                snapshot: richest.snapshot.clone(),
                map: trace.railway().unwrap(),
                timetable: trace.timetable().unwrap(),
                name: path,
            });
        }
        assert!(sessions.len() > 100);
        sessions
    }

    /// How many values there are in this one, itself included.
    fn size(value: &Value) -> usize {
        1 + match value {
            Value::Array(items) => items.iter().map(size).sum(),
            Value::Object(fields) => fields.values().map(size).sum(),
            _ => 0,
        }
    }

    fn nth(value: &mut Value, mut at: usize) -> &mut Value {
        if at == 0 {
            return value;
        }
        at -= 1;
        let children: Vec<&mut Value> = match value {
            Value::Array(items) => items.iter_mut().collect(),
            Value::Object(fields) => fields.values_mut().collect(),
            _ => unreachable!("only lists and objects have parts"),
        };
        for child in children {
            let inside = size(child);
            if at < inside {
                return nth(child, at);
            }
            at -= inside;
        }
        unreachable!("the place is inside the value")
    }

    fn damaged_number(random: &mut Random, was: f64) -> Value {
        let whole = was as i64;
        match random.below(16) {
            0 => json!(0),
            1 => json!(1),
            2 => json!(-1),
            3 => json!(2),
            4 => json!(whole.wrapping_add(1)),
            5 => json!(whole.wrapping_sub(1)),
            6 => json!(random.below(64)),
            7 => json!(random.below(5000)),
            8 => json!(-1e300),
            9 => json!(1e300),
            10 => json!(i64::MAX),
            11 => json!(i64::MIN),
            12 => json!(u32::MAX),
            13 => json!(was * 1000.0),
            14 => json!(1e-300),
            _ => json!(was + 0.5),
        }
    }

    /// Puts one seg of the session over another, so that what is left is still well formed.
    fn graft(random: &mut Random, state: &mut Value) {
        fn segs<'a>(value: &'a mut Value, found: &mut Vec<&'a mut Value>) {
            match value {
                Value::Object(fields) if fields.contains_key("entry") => found.push(value),
                Value::Object(fields) => fields.values_mut().for_each(|v| segs(v, found)),
                Value::Array(items) => items.iter_mut().for_each(|v| segs(v, found)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        segs(state, &mut found);
        if found.is_empty() {
            return;
        }
        let from = found[random.below(found.len())].clone();
        let to = random.below(found.len());
        *found[to] = from;
    }

    fn damage(random: &mut Random, snapshot: &mut Value) {
        // why: the log is most of a snapshot and nothing is run from it, so most damage is to the state.
        let snapshot = if random.below(20) == 0 || snapshot.get("state").is_none() {
            snapshot
        } else {
            &mut snapshot["state"]
        };
        if random.below(10) == 0 {
            graft(random, snapshot);
            return;
        }
        let place = random.below(size(snapshot));
        let target = nth(snapshot, place);
        match target {
            Value::Number(n) => {
                let was = n.as_f64().unwrap_or(0.0);
                *target = damaged_number(random, was);
            }
            Value::Bool(b) => *b = !*b,
            Value::String(text) => {
                const WORDS: [&str; 12] = [
                    "",
                    "running",
                    "waiting",
                    "dwelling",
                    "finished",
                    "auto",
                    "signaller",
                    "timetable",
                    "down",
                    "lowering",
                    "stop",
                    "1A01",
                ];
                *text = WORDS[random.below(WORDS.len())].to_owned();
            }
            Value::Array(items) if !items.is_empty() => {
                let (a, b) = (random.below(items.len()), random.below(items.len()));
                match random.below(5) {
                    0 => {
                        items.remove(a);
                    }
                    1 => {
                        let copy = items[a].clone();
                        items.insert(b, copy);
                    }
                    2 => items.swap(a, b),
                    3 => items.clear(),
                    _ => {
                        let copy = items[a].clone();
                        items[b] = copy;
                    }
                }
            }
            Value::Array(items) => items.push(json!(random.below(5))),
            Value::Null => *target = json!(random.below(5)),
            Value::Object(_) => *target = Value::Null,
        }
    }

    /// Whether the damaged session was let in.
    fn play(session: &Session, snapshot: Value) -> bool {
        let Ok(snapshot) = parse_engine_snapshot(snapshot) else {
            return false;
        };
        let Ok(mut engine) = Engine::new(EngineOptions {
            snapshot: Some(snapshot),
            ..EngineOptions::new(&session.map, session.timetable.clone())
        }) else {
            return false;
        };
        let trains: Vec<TrainId> = engine.state().trains.iter().map(|t| t.id).collect();
        let train_id = trains.first().copied().unwrap_or(TrainId(1));
        let commands = [
            SimCommand::Run,
            SimCommand::SetAllAutoRoutes,
            SimCommand::TakeControl { train_id },
            SimCommand::ChangeDirection { train_id },
            SimCommand::MoveForwards { train_id },
            SimCommand::SignallerJoin { train_id },
            SimCommand::RestoreTimetable { train_id },
        ];
        for command in commands {
            engine.view();
            let messages: Vec<i64> = engine.state().messages.iter().map(|m| m.id).collect();
            for id in messages {
                engine.handle(SimCommand::Acknowledge { id });
            }
            engine.handle(command);
            // why: 30 steps at the slowest clock speed, and 480 at the fastest.
            engine.advance(3.0 * engine.state().speed.max(1.0));
            engine.drain_changes();
            engine.drain_timetables();
            engine.drain_log();
        }
        engine.snapshot();
        true
    }

    #[test]
    fn a_damaged_session_is_refused_or_plays() {
        let sessions = sessions();
        let (sender, receiver) = mpsc::channel();
        let cores = thread::available_parallelism().map_or(1, usize::from) as u64;
        let mut failures = Vec::new();
        let mut accepted = 0;
        thread::scope(|scope| {
            for first in 0..cores {
                let (sender, sessions) = (sender.clone(), &sessions);
                scope.spawn(move || {
                    for case in (first..CASES).step_by(cores as usize) {
                        let mut random = Random(case);
                        let session = &sessions[random.below(sessions.len())];
                        let mut snapshot = session.snapshot.clone();
                        for _ in 0..=random.below(3) {
                            damage(&mut random, &mut snapshot);
                        }
                        sender.send((case, None)).unwrap();
                        let played = catch_unwind(AssertUnwindSafe(|| play(session, snapshot)));
                        let outcome = played.map_err(|_| session.name.clone());
                        sender.send((case, Some(outcome))).unwrap();
                    }
                });
            }
            drop(sender);
            let mut running = std::collections::BTreeSet::new();
            loop {
                match receiver.recv_timeout(LONGEST_CASE) {
                    Ok((case, None)) => {
                        running.insert(case);
                    }
                    Ok((case, Some(outcome))) => {
                        running.remove(&case);
                        match outcome {
                            Ok(played) => accepted += u64::from(played),
                            Err(name) => failures.push(format!("case {case}: {name}")),
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    // why: a thread that hangs cannot be stopped, so the test run is.
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        eprintln!("these cases hang: {running:?}");
                        std::process::abort();
                    }
                }
            }
        });
        assert!(failures.is_empty(), "panicked: {failures:#?}");
        assert!(accepted > CASES / 10, "only {accepted} were let in");
        println!("{accepted} of {CASES} damaged sessions were let in");
    }
}
