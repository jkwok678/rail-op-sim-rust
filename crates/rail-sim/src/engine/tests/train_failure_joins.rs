//! Failed trains joined to others, by the signaller or by the timetable.

use rail_core::timetable::TrainSpec;

use super::train_failures::{LONG, fail_now, failing};
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;
use crate::types::SimCommand::*;
use crate::types::{SimMessage, TrainId, WaitReason};

fn power(s: &Session, id: TrainId) -> (bool, f64) {
    (s.train(id).failed, s.train(id).power_w)
}

fn train_ahead_of(s: &Session, id: TrainId) -> bool {
    let trains = s.view().trains;
    trains
        .iter()
        .find(|train| train.id == id)
        .unwrap()
        .train_ahead
}

const RESCUER: TrainSpec = TrainSpec {
    max_speed_kmh: 40.0,
    power_kw: 1000.0,
    ..TRAIN
};

#[test]
fn a_rescuer_drives_up_from_behind_and_the_pair_moves_on_its_power_alone() {
    let mut s = failing(&line(LONG), Vec::new());
    let crawling = TrainSpec {
        start_speed_kmh: 3.0,
        ..TRAIN
    };
    let failed = s.add_train_as(cell(10, 0), cell(11, 0), &crawling);
    fail_now(&mut s);
    let rescuer = s.add_train_as(cell(1, 0), cell(2, 0), &RESCUER);
    s.take_control(failed);
    s.take_control(rescuer);
    assert!(!train_ahead_of(&s, rescuer));
    s.order(MoveForwards { train_id: rescuer });
    s.advance(180.0);
    let train = s.train(rescuer);
    assert_eq!((train.speed, train.wait), (0.0, Some(WaitReason::Train)));
    assert!(train_ahead_of(&s, rescuer));
    assert!(!train_ahead_of(&s, failed));

    s.order(SignallerJoin { train_id: rescuer });
    assert_eq!(s.state().trains.ids(), [failed]);
    assert_eq!(power(&s, failed), (false, 1_000_000.0));
    s.order(MoveForwards { train_id: failed });
    s.advance(10.0);
    assert!(s.train(failed).speed > 0.0);
}

#[test]
fn a_failed_train_and_the_working_one_in_front_join_from_either() {
    for from_failed in [true, false] {
        let mut s = failing(&line(LONG), Vec::new());
        let failed = s.add_train(cell(2, 0), cell(3, 0));
        fail_now(&mut s);
        let rescuer = s.add_train_as(cell(4, 0), cell(5, 0), &RESCUER);
        s.take_control(failed);
        s.take_control(rescuer);
        if !from_failed {
            s.order(ChangeDirection { train_id: rescuer });
        }
        s.advance(1.0);
        let asked = if from_failed { failed } else { rescuer };
        assert!(train_ahead_of(&s, asked));
        s.order(SignallerJoin { train_id: asked });
        let [left] = s.state().trains.ids()[..] else {
            panic!("not one train");
        };
        assert_eq!(power(&s, left), (false, 1_000_000.0));
    }
}

#[test]
fn a_failed_train_joined_to_no_working_engine_stays_failed_until_repaired() {
    for (failed, power_w) in [(true, 2_000_000.0), (false, 0.0)] {
        let mut s = failing(&line(LONG), Vec::new());
        let ahead = s.add_train(cell(4, 0), cell(5, 0));
        let behind = s.add_train(cell(2, 0), cell(3, 0));
        s.take_control(ahead);
        s.take_control(behind);
        s.train_mut(ahead).failed = failed;
        s.train_mut(ahead).power_w = power_w;
        s.train_mut(behind).failed = true;
        s.order(SignallerJoin { train_id: behind });
        assert_eq!(power(&s, ahead), (true, power_w + 2_000_000.0));
        s.order(RepairTrain { train_id: ahead });
        assert_eq!(power(&s, ahead), (false, power_w + 2_000_000.0));
    }
}

const REFUSED: &str = "1B01: A failed train can't join another under timetable control";

/// The two stand end to end, 1B01 booked to join on to 1A01 a minute in.
fn couple() -> (Session, TrainId, TrainId) {
    let map = named_line("X-PPPP-X", &[(&[2, 3, 4, 5], "Bay")]);
    let onto = vec![
        start("06:00", 2, 3),
        joined_by("06:01", "1B01"),
        remain_here(),
    ];
    let joining = vec![start("06:00", 4, 5), finish_join("06:01", "1A01")];
    let services = vec![service("1A01", onto), service("1B01", joining)];
    let mut s = failing(&map, services);
    s.advance(5.0);
    let (onto, joining) = (s.headed("1A01"), s.headed("1B01"));
    (s, onto, joining)
}

fn repair(s: &mut Session, train_id: TrainId) {
    s.take_control(train_id);
    s.order(RepairTrain { train_id });
    s.order(RestoreTimetable { train_id });
}

#[test]
fn a_timetabled_join_ends_the_failure_of_the_train_that_is_joined() {
    let (mut s, onto, _) = couple();
    s.train_mut(onto).failed = true;
    s.advance(120.0);
    assert_eq!(s.state().trains.ids(), [onto]);
    assert_eq!(power(&s, onto), (false, 2_000_000.0));
    assert!(s.state().messages.is_empty());
}

#[test]
fn a_timetabled_join_is_refused_once_to_a_failed_train_and_goes_ahead_after_a_repair() {
    let (mut s, onto, train_id) = couple();
    s.train_mut(train_id).failed = true;
    s.drain_log();
    s.advance(120.0);
    let time = s.state().time;
    assert!((time - t("06:01")).abs() < 0.5, "{time}");
    assert_eq!(s.view().message.unwrap().text, REFUSED);
    let lines = s.drain_log();
    let texts: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, [format!("06:01:00 WARNING: {REFUSED}")]);
    assert_eq!(on_screen(&lines), [format!("06:01:00: {REFUSED}")]);
    s.order(Acknowledge { id: 1 });

    s.advance(120.0);
    s.take_control(train_id);
    s.order(RestoreTimetable { train_id });
    s.advance(120.0);
    assert!(s.state().messages.is_empty());
    assert_eq!(s.state().trains.len(), 2);

    repair(&mut s, train_id);
    s.advance(60.0);
    assert_eq!(s.state().trains.ids(), [onto]);
    assert_eq!(s.train(onto).power_w, 4_000_000.0);
}

#[test]
fn a_timetabled_join_is_refused_again_after_a_repair_and_a_second_failure() {
    let (mut s, _, joining) = couple();
    for id in [1, 2] {
        s.train_mut(joining).failed = true;
        s.advance(120.0);
        let text = REFUSED.to_owned();
        assert_eq!(s.state().messages, [SimMessage { id, text }]);
        s.order(Acknowledge { id });
        repair(&mut s, joining);
    }
}
