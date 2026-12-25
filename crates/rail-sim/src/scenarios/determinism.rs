//! The same commands give the same session, whether replayed, resumed or stepped otherwise.

use proptest::prelude::*;
use proptest::sample::Index;

use super::cases;
use super::command_logs::{Step, aligned_log, half_steps, log, play, same};
use crate::engine::Engine;
use crate::snapshot::{EngineSnapshot, parse_engine_snapshot};

/// Everything a host can read back from an engine.
///
/// why: so "the same" means the same to the signaller and to a save.
fn same_to_the_host(found: &mut Engine, expected: &mut Engine) -> Result<(), TestCaseError> {
    same("snapshot", &found.snapshot(), &expected.snapshot())?;
    same("view", &found.view(), &expected.view())?;
    let timetables = found.drain_timetables();
    same("timetables", &timetables, &expected.drain_timetables())
}

/// why: the same path a saved session takes, through text and the check that guards loading it.
fn save_and_load(engine: &Engine) -> EngineSnapshot {
    let text = serde_json::to_string(&engine.snapshot()).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    parse_engine_snapshot(value).unwrap()
}

proptest! {
    #![proptest_config(cases(1000))]

    #[test]
    fn a_command_log_replays_to_the_same_session(log in log()) {
        let (mut a, mut b) = (log.session.engine(), log.session.engine());
        same("results", &play(&mut b, &log.steps), &play(&mut a, &log.steps))?;
        same("log", &b.drain_log(), &a.drain_log())?;
        same_to_the_host(&mut b, &mut a)?;
    }

    #[test]
    fn a_session_saved_at_any_point_resumes_and_ends_as_if_never_stopped(
        log in log(),
        at in any::<Index>(),
    ) {
        let (before, after) = log.steps.split_at(at.index(log.steps.len() + 1));
        let mut straight = log.session.engine();
        let straight_results = play(&mut straight, &log.steps);

        let mut first = log.session.engine();
        play(&mut first, before);
        let saved = save_and_load(&first);
        let run = saved.state.run;
        let mut resumed = log.session.engine_from(Some(saved));
        // why: a session resumes paused, so the clock is started again only if it was running. Set directly, as a message waiting in the save refuses the command.
        resumed.state_mut().run = run;
        let resumed_results = play(&mut resumed, after);

        let commands = before.iter().filter(|step| matches!(step, Step::Command(_)));
        let results_after = straight_results[commands.count()..].to_vec();
        same("results", &resumed_results, &results_after)?;
        same("snapshot", &resumed.snapshot(), &straight.snapshot())?;
        same("view", &resumed.view(), &straight.view())?;
    }

    #[test]
    fn any_reachable_session_saves_and_loads_unchanged(log in log()) {
        let mut engine = log.session.engine();
        play(&mut engine, &log.steps);
        same("snapshot", &save_and_load(&engine), &engine.snapshot())?;
    }

    #[test]
    fn a_session_steps_the_same_however_an_advance_is_split(
        log in aligned_log(),
        a in half_steps(),
        b in half_steps(),
    ) {
        let (mut whole, mut split) = (log.session.engine(), log.session.engine());
        play(&mut whole, &log.steps);
        play(&mut split, &log.steps);
        whole.advance(a + b);
        split.advance(a);
        split.advance(b);
        // why: the carry left over may differ in its last float bits; whether it reaches another step does not.
        let (mut whole_state, mut split_state) = (whole.state().clone(), split.state().clone());
        prop_assert!((split_state.carry - whole_state.carry).abs() < 5e-10);
        (whole_state.carry, split_state.carry) = (0.0, 0.0);
        same("state", &split_state, &whole_state)?;
        same("log", &split.drain_log(), &whole.drain_log())?;
    }
}
