//! Two hours of Llandudno Junction, put away half way and taken up again.

use std::fs;
use std::path::Path;

use rail_core::map::RailMap;
use rail_core::timetable::Timetable;

use super::signaller::Signaller;
use crate::engine::{Engine, EngineOptions};
use crate::snapshot::{EngineSnapshot, parse_engine_snapshot};
use crate::types::{RunState, SimCommand};

const HOUR_S: u32 = 3600;

fn play(engine: &mut Engine, seconds: u32) {
    let mut signaller = Signaller::new(engine);
    for _ in 0..seconds {
        signaller.work(engine);
        engine.advance(1.0);
    }
}

fn as_saved(engine: &Engine) -> EngineSnapshot {
    let text = serde_json::to_string(&engine.snapshot()).unwrap();
    parse_engine_snapshot(&mut serde_json::Deserializer::from_str(&text)).unwrap()
}

#[test]
fn a_session_put_away_half_way_ends_as_one_played_through() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/llandudno-junction");
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    let map = RailMap::from_yaml(&read("railway.yaml")).unwrap();
    let timetable = Timetable::from_yaml(&read("timetables/fri-0700-1100.yaml")).unwrap();

    let mut through = Engine::new(EngineOptions::new(&map, timetable.clone())).unwrap();
    assert!(through.handle(SimCommand::Run).ok);
    play(&mut through, HOUR_S);

    let mut options = EngineOptions::new(&map, timetable);
    options.snapshot = Some(as_saved(&through));
    let mut resumed = Engine::new(options).unwrap();
    assert_eq!(resumed.state().run, RunState::Paused);
    assert!(resumed.handle(SimCommand::Run).ok);

    // why: both pause and run, as either leaves a line in the log.
    assert!(through.handle(SimCommand::Pause).ok);
    assert!(through.handle(SimCommand::Run).ok);
    play(&mut through, HOUR_S);
    play(&mut resumed, HOUR_S);

    let state = through.state();
    assert!((state.time - through.timetable().start_time - 7200.0).abs() < 1e-3);
    let counters = &state.counters;
    assert!(counters.on_time_deps > 10.0, "{counters:?}");
    assert_eq!(
        counters.crashed_trains + counters.spads + counters.derailments,
        0.0
    );
    assert_eq!(resumed.state(), state);
    assert_eq!(resumed.view(), through.view());
}
