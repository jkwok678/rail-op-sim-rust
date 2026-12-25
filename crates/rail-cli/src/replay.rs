//! Plays recorded sessions in the engine and tells where it first does something else.

use std::num::NonZero;
use std::panic::catch_unwind;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rail_sim::engine::{Engine, EngineOptions};
use rail_sim::types::LogLine;
use serde::Serialize;
use serde_json::Value;

use crate::canonical::Canonical;
use crate::difference::first_difference;
use crate::trace::{Checkpoint, Digested, Input, Trace};

#[derive(Debug, Clone, Copy, Default)]
struct Options {
    /// Leaves out the views and the timetables, for an engine without them.
    no_view: bool,
    /// Tells how long the steps took.
    time: bool,
}

/// How a session went.
struct Played {
    steps: usize,
    /// The time in the engine alone, without digests and checkpoints.
    engine_time: Duration,
    /// Empty when the engine did all that the trace says.
    differences: Vec<String>,
}

/// `replay [--no-view] [--time] <file>...`. `None` if that is not what the arguments are.
pub fn command(arguments: &[&str]) -> Option<bool> {
    let mut options = Options::default();
    let mut paths = Vec::new();
    for &argument in arguments {
        match argument {
            "--no-view" => options.no_view = true,
            "--time" => options.time = true,
            _ if argument.starts_with("--") => return None,
            path => paths.push(path),
        }
    }
    (!paths.is_empty()).then(|| replay_files(&paths, options))
}

/// Replays each file and prints a line for it. `false` if any of them differs or cannot be read.
fn replay_files(paths: &[&str], options: Options) -> bool {
    let next = AtomicUsize::new(0);
    let all_match = AtomicBool::new(true);
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    thread::scope(|scope| {
        for _ in 0..cores.min(paths.len()) {
            scope.spawn(|| {
                while let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                    // why: a rule the engine takes for impossible panics, and the other files are still worth playing.
                    let line = catch_unwind(|| report(path, options))
                        .unwrap_or_else(|_| Err("the engine panicked".to_owned()));
                    match line {
                        Ok(line) => println!("{path}: {line}"),
                        Err(line) => {
                            all_match.store(false, Ordering::Relaxed);
                            println!("{path}: {line}");
                        }
                    }
                }
            });
        }
    });
    all_match.into_inner()
}

fn report(path: &str, options: Options) -> Result<String, String> {
    let played = play(&Trace::read(path)?, options)?;
    if !played.differences.is_empty() {
        return Err(played.differences.join("; "));
    }
    let mut line = format!("{} steps match", played.steps);
    if options.time {
        let ms = played.engine_time.as_secs_f64() * 1e3;
        line += &format!(", {ms:.1} ms in the engine");
    }
    Ok(line)
}

fn play(trace: &Trace, options: Options) -> Result<Played, String> {
    let map = trace.railway()?;
    let mut engine = Engine::new(EngineOptions {
        map: &map,
        timetable: trace.timetable()?,
        snapshot: trace.options.snapshot.clone(),
        seed: trace.options.seed,
        chances: trace.options.chances,
    })
    .map_err(|error| error.to_string())?;

    let mut played = Played {
        steps: 0,
        engine_time: Duration::ZERO,
        differences: Vec::new(),
    };
    let mut canonical = Canonical::default();
    let mut checkpoints = trace.checkpoints.iter().peekable();
    let mut log = engine.drain_log();

    if let Some(first) = checkpoints.next_if(|checkpoint| checkpoint.after == 0)
        && let Some(difference) = compare(first, &mut engine, &log, options)?
    {
        played.differences.push(difference);
        return Ok(played);
    }
    log.clear();

    for (at, step) in trace.steps.iter().enumerate() {
        let number = at + 1;
        let start = Instant::now();
        let result = match &step.input {
            Input::Handle { command, .. } => Some(engine.handle(command.clone())),
            Input::Advance(seconds) => {
                engine.advance(*seconds);
                None
            }
        };
        played.engine_time += start.elapsed();
        played.steps = number;
        let new_log = engine.drain_log();

        // why: only the first difference is worth telling, then the next checkpoint names the field.
        if played.differences.is_empty() {
            if let (Input::Handle { result: want, .. }, Some(got)) = (&step.input, &result)
                && let Some(difference) = first_difference(want, &json(got)?, "result")
            {
                played
                    .differences
                    .push(format!("step {number}, {difference}"));
            }
            let digest = canonical
                .digest(&Digested {
                    log_cut: engine.log_cut(),
                    max_lateness: engine.max_lateness(),
                    new_log: &new_log,
                    state: engine.state(),
                })
                .map_err(|error| format!("step {number}: {error}"))?;
            if digest != step.digest && played.differences.is_empty() {
                played.differences.push(format!(
                    "step {number} ({}), digest: the trace has {}, the engine gives {digest}",
                    said(&step.input)?,
                    step.digest
                ));
            }
        }

        log.extend(new_log);
        if let Some(checkpoint) = checkpoints.next_if(|checkpoint| checkpoint.after == number) {
            if let Some(difference) = compare(checkpoint, &mut engine, &log, options)? {
                played.differences.push(difference);
            }
            log.clear();
            if !played.differences.is_empty() {
                return Ok(played);
            }
        }
    }
    if let Some(checkpoint) = checkpoints.next() {
        played.differences.push(format!(
            "checkpoint after step {}, which the trace does not have",
            checkpoint.after
        ));
    }
    Ok(played)
}

/// The first field of a checkpoint that the engine has otherwise.
fn compare(
    want: &Checkpoint,
    engine: &mut Engine,
    log: &[LogLine],
    options: Options,
) -> Result<Option<String>, String> {
    let mut fields = vec![
        (&want.snapshot, json(&engine.snapshot())?, "snapshot"),
        (&want.log, json(log)?, "log"),
    ];
    if !options.no_view {
        fields.push((&want.view, json(&engine.view())?, "view"));
        let timetables = json(&engine.drain_timetables())?;
        fields.push((&want.timetables, timetables, "timetables"));
    }
    Ok(fields.iter().find_map(|(want_field, got, name)| {
        first_difference(want_field, got, name)
            .map(|difference| format!("after step {}, {difference}", want.after))
    }))
}

fn json<T: Serialize + ?Sized>(value: &T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

/// What was asked of the engine, short enough for a line.
fn said(input: &Input) -> Result<String, String> {
    match input {
        Input::Handle { command, .. } => serde_json::to_string(command).map_err(|e| e.to_string()),
        Input::Advance(seconds) => Ok(format!("advance {seconds}")),
    }
}
