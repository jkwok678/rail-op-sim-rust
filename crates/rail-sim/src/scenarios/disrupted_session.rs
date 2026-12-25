//! Lea Valley at the peak, played by the scripted signaller.

use std::env;
use std::fs::{self, File};
use std::path::PathBuf;

use flate2::read::GzDecoder;
use indexmap::IndexSet;
use rail_core::map::RailMap;
use rail_core::timetable::{Action, Timetable, parse_timetable};
use serde::Deserialize;
use serde_json::Value;

use super::signaller::Signaller;
use crate::chances::{ByLevel, Chances, RAILOS_CHANCES};
use crate::disruptions::DisruptionLevel;
use crate::engine::{Engine, EngineOptions};
use crate::failures::failure_kind;
use crate::fixtures::t;
use crate::invariants::{InvariantOptions, check_invariants};
use crate::types::SimCommand;

const SHORT_MINUTES: u32 = 20;
const CHECK_EVERY_S: u32 = 20;
const HOURS_BETWEEN_TRAIN_FAILURES: f64 = 10.0;

const fn at_every_level(one_in: f64) -> ByLevel {
    ByLevel {
        minor: one_in,
        moderate: one_in,
        major: one_in,
    }
}

/// why: RailOS's own chances would give a short session almost nothing.
const OFTEN: Chances = Chances {
    train_failure_steps_per_hour: RAILOS_CHANCES.train_failure_steps_per_hour / 60.0,
    points: at_every_level(8.0),
    signal: at_every_level(8.0),
    track_days: at_every_level(2.0),
};

fn env_count(name: &str, fallback: u32) -> u32 {
    let count = env::var(name).ok().and_then(|text| text.parse().ok());
    count.filter(|&count| count > 0).unwrap_or(fallback)
}

fn repository(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// why: the first trains are hours before the peak, and one that would already be out has nowhere to start from.
fn from_the_peak(mut timetable: Timetable) -> Timetable {
    let peak = t("07:00");
    timetable.start_time = peak;
    timetable
        .services
        .retain(|service| match service.actions.first() {
            Some(Action::StartNew(start)) => start.time >= peak,
            _ => true,
        });
    timetable
}

/// why: short by default, at the peak and with failures made common. The whole
/// session, whose last two hours are the peak, takes longer:
/// `SESSION_MINUTES=270 SESSION_SEED=2 cargo test -p rail-sim every_disruption`.
#[test]
fn a_busy_railway_with_every_disruption_at_major_is_played_without_an_accident() {
    let minutes = env_count("SESSION_MINUTES", SHORT_MINUTES);
    let read = |name: &str| fs::read_to_string(repository("test-data").join(name)).unwrap();
    let map = RailMap::from_yaml(&read("Lea Valley.railway.yaml")).unwrap();
    let timetable = Timetable::from_yaml(&read("Lea Valley Lines 2022.timetable.yaml")).unwrap();
    let (timetable, chances) = if minutes == SHORT_MINUTES {
        (from_the_peak(timetable), OFTEN)
    } else {
        (timetable, RAILOS_CHANCES)
    };
    let mut engine = Engine::new(EngineOptions {
        map: &map,
        timetable,
        snapshot: None,
        seed: env_count("SESSION_SEED", 1),
        chances,
    })
    .unwrap();
    let mut signaller = Signaller::new(&engine);
    let mode = DisruptionLevel::Major;
    for command in [
        SimCommand::SetDelayMode { mode },
        SimCommand::SetFailureMode { mode },
        SimCommand::SetTrainFailureRate {
            hours: HOURS_BETWEEN_TRAIN_FAILURES,
        },
        SimCommand::SetAllAutoRoutes,
        SimCommand::Run,
    ] {
        assert!(engine.handle(command.clone()).ok, "{command:?}");
    }

    let mut failed = IndexSet::new();
    let end = engine.state().time + f64::from(minutes) * 60.0;
    for second in 1.. {
        if engine.state().time >= end {
            break;
        }
        signaller.work(&mut engine);
        engine.advance(1.0);
        let (graph, state) = (engine.graph(), engine.state());
        failed.extend(state.failures.iter().map(|f| failure_kind(&graph[f.node])));
        if second % CHECK_EVERY_S == 0 {
            let options = InvariantOptions {
                safe: true,
                ..InvariantOptions::default()
            };
            let broken = check_invariants(&engine, None, options);
            assert!(broken.is_empty(), "at {}: {broken:#?}", state.time);
        }
    }

    assert!(!failed.is_empty());
    let counters = &engine.state().counters;
    assert!(counters.train_failures > 0.0);
    assert!(signaller.tally.trains_repaired > 0, "{:?}", signaller.tally);
    assert!(counters.on_time_deps > 0.0);
}

/// why: only the parts of a recording this needs.
#[derive(Deserialize)]
struct Recording {
    railway: Value,
    timetable: Value,
    options: Options,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Options {
    seed: u32,
    chances: Chances,
}

#[derive(Deserialize)]
struct Step {
    cmd: Option<SimCommand>,
    advance: Option<f64>,
}

/// why: how well a session is played says little about whether the script is right, and the web engine's own signaller played these.
#[test]
fn the_signaller_gives_the_recorded_commands() {
    for name in ["lea-valley-calm", "lea-valley-major"] {
        let file = File::open(repository("traces").join(format!("{name}.json.gz"))).unwrap();
        let text = std::io::read_to_string(GzDecoder::new(file)).unwrap();
        let recording: Recording = serde_json::from_str(&text).unwrap();
        let map = RailMap::from_yaml(&recording.railway.to_string()).unwrap();
        let mut engine = Engine::new(EngineOptions {
            map: &map,
            timetable: parse_timetable(recording.timetable).unwrap(),
            snapshot: None,
            seed: recording.options.seed,
            chances: recording.options.chances,
        })
        .unwrap();
        let mut signaller = Signaller::new(&engine);
        let started = |step: &Step| step.cmd == Some(SimCommand::Run);
        let opening = recording.steps.iter().position(started).unwrap() + 1;
        let (opening, played) = recording.steps.split_at(opening);
        for step in opening {
            engine.handle(step.cmd.clone().unwrap());
        }
        let mut recorded = Vec::new();
        for step in played {
            recorded.extend(step.cmd.clone());
            if let Some(seconds) = step.advance {
                signaller.work(&mut engine);
                let given = std::mem::take(&mut signaller.given);
                assert_eq!(given, recorded, "{name} at {}", engine.state().time);
                recorded.clear();
                engine.advance(seconds);
            }
        }
    }
}
