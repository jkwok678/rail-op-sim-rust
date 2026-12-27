//! Trains that lose their power, and their repair.

use rail_core::map::RailMap;
use rail_core::timetable::{Action, Service, Split, TrainSpec};
use serde_json::json;

use crate::chances::{Chances, RAILOS_CHANCES};
use crate::clock::SIM_DT;
use crate::engine::EngineOptions;
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;
use crate::snapshot::parse_engine_snapshot;
use crate::types::SimCommand::*;
use crate::types::{LogLevel, Train, TrainId, TrainStatus, WaitReason};
use crate::view_types::Due;

pub(super) const LONG: &str = "X----------------------------------------X";

/// why: at one step to the hour, an hour between failures means the very next step.
pub(super) fn failing(map: &RailMap, services: Vec<Service>) -> Session {
    let mut s = Session::new(EngineOptions {
        chances: Chances {
            train_failure_steps_per_hour: 1.0,
            ..RAILOS_CHANCES
        },
        ..EngineOptions::new(map, timetable(services))
    });
    s.order(Run);
    s
}

/// Fails every train that can fail, on one step, and returns what was said.
pub(super) fn fail_now(s: &mut Session) -> Vec<String> {
    s.state_mut().train_failure_hours = 1.0;
    s.advance(SIM_DT);
    s.state_mut().train_failure_hours = 0.0;
    let messages = s.state().messages.clone();
    let closed = messages.into_iter().map(|message| {
        s.order(Acknowledge { id: message.id });
        message.text
    });
    closed.collect()
}

fn standing(s: &mut Session) -> TrainId {
    s.add_train(cell(1, 0), cell(2, 0))
}

fn moving(s: &mut Session, start_speed_kmh: f64) -> TrainId {
    let spec = TrainSpec {
        start_speed_kmh,
        ..TRAIN
    };
    s.add_train_as(cell(1, 0), cell(2, 0), &spec)
}

#[test]
fn the_hours_between_failures_are_shown_and_fixed_once_the_clock_starts() {
    let mut s = session(&line(LONG));
    s.order(SetTrainFailureRate { hours: 9999.0 });
    assert_eq!(s.view().disruptions.train_failure_hours, 9999.0);
    s.order(Run);
    let started = "Train failures can only be set before the clock starts.";
    s.refused(SetTrainFailureRate { hours: 5.0 }, started);
    assert_eq!(s.state().train_failure_hours, 9999.0);
}

#[test]
fn a_failure_is_told_in_the_log_on_screen_and_in_a_message_and_counted() {
    let map = named_line("X-P-------X", &[(&[2], "Old Street")]);
    let mut s = failing(&map, Vec::new());
    let id = standing(&mut s);
    let what = "suffered an onboard power failure at Old Street";
    assert_eq!(fail_now(&mut s), [format!("1A01 has {what}")]);
    let lines = s.drain_log();
    let [line] = &lines[..] else {
        panic!("not one line: {lines:?}");
    };
    assert_eq!(line.text, format!("06:00:00 WARNING: 1A01 {what}"));
    assert_eq!(on_screen(&lines), [format!("06:00:00: 1A01 {what}")]);
    assert!(s.train(id).failed && s.view().trains[0].failed);
    assert_eq!(s.state().counters.train_failures, 1.0);
}

#[test]
fn a_failed_train_coasts_to_a_stand() {
    let mut s = failing(&line(LONG), Vec::new());
    let id = moving(&mut s, 72.0);
    fail_now(&mut s);
    let before = s.train(id).speed;
    s.advance(10.0);
    let lost = before - s.train(id).speed;
    assert!((lost - 0.3).abs() < 5e-7, "{lost}");
    s.train_mut(id).speed = 1.0;
    s.advance(40.0);
    let train = s.train(id);
    assert_eq!((train.speed, train.status), (0.0, TrainStatus::Waiting));
    assert_eq!(train.wait, Some(WaitReason::Power));
}

#[test]
fn a_failed_train_still_stops_at_a_red_signal() {
    let mut s = failing(&line("X-------->--X"), Vec::new());
    let id = moving(&mut s, 72.0);
    fail_now(&mut s);
    s.advance(120.0);
    assert_eq!(s.train(id).speed, 0.0);
    assert_eq!(s.state().counters.spads, 0.0);
}

#[test]
fn a_failed_train_calls_at_its_stop_but_leaves_only_once_repaired() {
    let map = named_line("X----PP------X", &[(&[5, 6], "Ashfield")]);
    let actions = vec![
        start("06:00", 1, 2),
        stop("Ashfield", "06:01", "06:03"),
        finish_exit("06:10", 13),
    ];
    let mut s = failing(&map, vec![service("1A01", actions)]);
    s.advance(45.0);
    s.drain_log();
    fail_now(&mut s);
    s.advance(300.0);
    let train_id = s.headed("1A01");
    assert_eq!(s.train(train_id).status, TrainStatus::Dwelling);
    let stuck = "06:03:00 WARNING: 1A01 can't depart because it has no power at Ashfield";
    assert!(s.log_texts().iter().any(|text| text == stuck));

    s.take_control(train_id);
    s.order(RepairTrain { train_id });
    s.order(RestoreTimetable { train_id });
    s.advance(300.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().counters.late_deps, 1.0);
}

#[test]
fn a_failed_train_is_due_an_action_once_it_stands_until_the_signaller_takes_it() {
    let mut s = failing(&line(LONG), Vec::new());
    let id = moving(&mut s, 3.0);
    fail_now(&mut s);
    assert!(s.view().actions_due.is_empty());
    s.advance(60.0);
    let due = s.view().actions_due;
    let [action] = &due[..] else {
        panic!("not one action: {due:?}");
    };
    assert_eq!((action.headcode.as_str(), action.due), ("1A01", Due::Now));
    s.take_control(id);
    assert!(s.view().actions_due.is_empty());
}

#[test]
fn a_failed_train_splits_into_two_that_share_its_power_and_can_each_be_repaired() {
    let map = named_line("X-PPPP-X", &[(&[2, 3, 4, 5], "Bay")]);
    let split = Action::FrontSplit(Split {
        warning: None,
        time: t("06:01"),
        new_ref: "2B01".to_owned(),
        mass_percent: Some(50.0),
        power_percent: Some(25.0),
    });
    let services = vec![
        service("1A01", vec![start("06:00", 2, 3), split, remain_here()]),
        takeover(
            "2B01",
            vec![start_from_split("06:01", "1A01"), remain_here()],
        ),
    ];
    let mut s = failing(&map, services);
    s.advance(5.0);
    fail_now(&mut s);
    s.advance(120.0);
    for (headcode, power_w) in [("1A01", 1_500_000.0), ("2B01", 500_000.0)] {
        let train_id = s.headed(headcode);
        let power = |s: &Session| (s.train(train_id).failed, s.train(train_id).power_w);
        assert_eq!(power(&s), (true, power_w));
        s.take_control(train_id);
        s.order(RepairTrain { train_id });
        assert_eq!(power(&s), (false, power_w));
    }
}

#[test]
fn a_train_already_out_of_use_does_not_fail() {
    type Change = fn(&mut Train);
    let cases: [(&str, Change); 5] = [
        ("twice", |train| train.failed = true),
        ("without power", |train| train.power_w = 0.0),
        ("finished", |train| train.working.done = true),
        ("crashed", |train| train.status = TrainStatus::Crashed),
        ("derailed", |train| train.status = TrainStatus::Derailed),
    ];
    for (name, change) in cases {
        let mut s = failing(&line(LONG), Vec::new());
        let id = standing(&mut s);
        change(s.train_mut(id));
        let before = s.state().random;
        assert!(fail_now(&mut s).is_empty(), "{name}");
        assert_eq!(s.state().random, before, "{name}");
    }
}

#[test]
fn a_train_partly_on_an_exit_does_not_fail() {
    let mut s = failing(&line(LONG), Vec::new());
    s.add_train(cell(0, 0), cell(1, 0));
    assert!(fail_now(&mut s).is_empty());
}

#[test]
fn a_train_under_signaller_control_fails_only_when_moving() {
    let mut s = failing(&line(LONG), Vec::new());
    let train_id = standing(&mut s);
    s.take_control(train_id);
    assert!(fail_now(&mut s).is_empty());
    s.order(MoveForwards { train_id });
    s.advance(5.0);
    assert_eq!(fail_now(&mut s).len(), 1);
}

#[test]
fn a_repair_needs_a_failed_train_stopped_under_signaller_control() {
    let mut s = failing(&line(LONG), Vec::new());
    let train_id = moving(&mut s, 72.0);
    s.refused(RepairTrain { train_id }, "The train has not failed.");
    fail_now(&mut s);
    let control = "Take signaller control before repairing the train.";
    s.refused(RepairTrain { train_id }, control);
    s.take_control(train_id);
    let stopped = "Train must be stopped before it can be repaired.";
    s.refused(RepairTrain { train_id }, stopped);
    assert!(s.train(train_id).failed);
}

#[test]
fn a_repair_gives_back_the_power_and_leaves_the_train_to_the_signaller() {
    let mut s = failing(&line(LONG), Vec::new());
    let train_id = moving(&mut s, 3.0);
    let power_w = s.train(train_id).power_w;
    fail_now(&mut s);
    s.take_control(train_id);
    s.advance(60.0);
    s.refused(MoveForwards { train_id }, "The train has no power.");
    s.drain_log();

    s.order(RepairTrain { train_id });
    assert_eq!(s.train(train_id).power_w, power_w);
    s.advance(10.0);
    let train = s.train(train_id);
    assert_eq!(
        (train.speed, train.wait),
        (0.0, Some(WaitReason::Signaller))
    );
    assert!(s.state().messages.is_empty());
    let repaired = &s.drain_log()[0];
    assert_eq!((repaired.level, &repaired.screen), (LogLevel::Info, &None));
    let text = "1A01 failure repaired at (3, 0)";
    assert!(repaired.text.contains(text), "{}", repaired.text);

    s.order(MoveForwards { train_id });
    s.advance(5.0);
    assert!(s.train(train_id).speed > 0.0);
}

/// 2B02 may be called on past the signal in cell 2.
fn waiting_outside() -> (Session, TrainId) {
    let map = named_line("-->-PPPP]", &[(&[4, 5, 6, 7], "Bay")]);
    let calls = |rear, front| {
        vec![
            start("06:00", rear, front),
            arrive("Bay", "06:05"),
            remain_here(),
        ]
    };
    let services = vec![service("1A01", calls(6, 7)), service("2B02", calls(0, 1))];
    let mut s = failing(&map, services);
    s.advance(60.0);
    let id = s.headed("2B02");
    assert!(may_call_on(&s, id));
    (s, id)
}

fn may_call_on(s: &Session, id: crate::types::TrainId) -> bool {
    s.view()
        .trains
        .iter()
        .any(|train| train.id == id && train.calling_on_allowed)
}

#[test]
fn a_failed_train_is_not_called_on_until_it_is_repaired() {
    let (mut s, train_id) = waiting_outside();
    let call_on = CallOn { at: cell(2, 0) };
    fail_now(&mut s);
    assert!(!may_call_on(&s, train_id));
    let refusal = "No train can be called on at that signal.";
    s.refused(call_on.clone(), refusal);

    s.take_control(train_id);
    s.order(RepairTrain { train_id });
    s.advance(1.0);
    s.order(RestoreTimetable { train_id });
    s.advance(1.0);
    s.order(call_on);
}

#[test]
fn calling_on_ends_when_the_train_fails_and_the_signal_holds_it_again() {
    let (mut s, id) = waiting_outside();
    s.order(CallOn { at: cell(2, 0) });
    fail_now(&mut s);
    let train = s.train(id);
    assert!(!train.calling_on);
    assert_eq!(train.allowed_call_on_node, None);
    assert!(s.state().calling_on_signals.is_empty());
    s.advance(60.0);
    assert_eq!(s.train(id).speed, 0.0);
    assert_eq!(s.state().counters.spads, 0.0);
}

#[test]
fn a_saved_session_keeps_its_failed_trains_and_the_hours() {
    let mut s = failing(&line(LONG), Vec::new());
    standing(&mut s);
    fail_now(&mut s);
    s.state_mut().train_failure_hours = 24.0;
    let state = parse_engine_snapshot(json!(s.snapshot())).unwrap().state;
    assert_eq!(state.train_failure_hours, 24.0);
    assert!(state.trains.iter().all(|train| train.failed));
    assert_eq!(state.trains.len(), 1);
    assert_eq!(state.counters.train_failures, 1.0);
}
