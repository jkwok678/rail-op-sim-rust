//! How RailOS trains run: they obey signals, and nothing else keeps them from harm.

use rail_core::timetable::{Action, Service, StartNew, TrainSpec};

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{Session, TRAIN, cell, line, passing_loop, service, t};
use crate::graph::seg_length;
use crate::snapshot::parse_engine_snapshot;
use crate::types::{CommandResult, RouteKind, SimCommand, TrainId, TrainStatus, WaitReason};

/// Puts on 9Z99, which the timetable knows nothing of, standing still.
fn add_standing(s: &mut Session, rear: i32, front: i32) -> TrainId {
    let id = s.add_train(cell(rear, 0), cell(front, 0));
    s.train_mut(id).headcode = "9Z99".to_owned();
    s.train_mut(id).status = TrainStatus::Dwelling;
    id
}

fn throw_points(s: &mut Session, gx: i32) {
    s.handle(SimCommand::TogglePoints { at: cell(gx, 0) });
}

#[test]
fn a_train_ahead_with_no_signal_between_is_run_into() {
    let mut s = running(&line("X--------->-X"));
    let ahead = s.add_train(cell(8, 0), cell(9, 0));
    let behind = s.add_train(cell(1, 0), cell(2, 0));
    s.advance(200.0);
    assert_eq!(s.train(ahead).status, TrainStatus::Crashed);
    assert_eq!(s.train(behind).status, TrainStatus::Crashed);
    assert_eq!(s.state().counters.spads, 0.0);
    assert_eq!(s.state().counters.crashed_trains, 2.0);
}

/// 1A01 sent into a platform with another train standing at 7 and 8.
fn into_bay(platforms: &[i32]) -> Session {
    let map = named_line("X----PPPP]", &[(platforms, "Bay")]);
    let actions = vec![start("06:00", 0, 1), arrive("Bay", "06:02"), remain_here()];
    let mut s = running_with(&map, vec![service("1A01", actions)]);
    add_standing(&mut s, 7, 8);
    s.advance(200.0);
    s
}

#[test]
fn a_train_ahead_in_the_platform_it_is_due_at_stops_it() {
    let mut s = into_bay(&[5, 6, 7, 8]);
    let id = s.headed("1A01");
    assert_eq!(s.train(id).status, TrainStatus::Finished);
    assert_eq!(s.front_cell(id), cell(6, 0));
    let log = s.log_texts();
    assert!(!saying(&log, "1A01 arrived at Bay").is_empty());
    assert_eq!(s.state().counters.crashed_trains, 0.0);
}

#[test]
fn a_train_filling_the_platform_is_run_into() {
    let s = into_bay(&[7, 8]);
    let id = s.headed("1A01");
    assert_eq!(s.train(id).status, TrainStatus::Crashed);
    assert_eq!(s.state().counters.crashed_trains, 2.0);
}

#[test]
fn a_train_right_behind_another_stands_until_the_line_is_clear_to_the_next_signal() {
    let mut s = running(&line("X-------->----X"));
    let ahead = s.add_train(cell(4, 0), cell(5, 0));
    s.train_mut(ahead).status = TrainStatus::Dwelling;
    let behind = s.add_train(cell(2, 0), cell(3, 0));
    s.advance(30.0);
    assert_eq!(s.train(behind).wait, Some(WaitReason::Train));

    s.train_mut(ahead).status = TrainStatus::Running;
    s.advance(60.0);
    assert_eq!(s.front_cell(ahead), cell(8, 0));
    assert_eq!(s.train(behind).speed, 0.0);
    assert_eq!(s.front_cell(behind), cell(3, 0));

    try_route(&mut s, 9, 14, RouteKind::Preferred);
    s.advance(120.0);
    assert_eq!(s.train(behind).wait, Some(WaitReason::Signal));
    assert_eq!(s.front_cell(behind), cell(8, 0));
    assert_eq!(s.state().counters.crashed_trains, 0.0);
}

#[test]
fn a_departure_behind_another_train_is_held_and_says_so_once() {
    let map = named_line("X-PPPP---->---X", &[(&[2, 3, 4, 5], "Ashfield")]);
    let actions = vec![
        start("06:00", 2, 3),
        depart("Ashfield", "06:01"),
        finish_exit("06:10", 14),
    ];
    let mut s = running_with(&map, vec![service("1A01", actions)]);
    let ahead = add_standing(&mut s, 4, 5);
    s.advance(150.0);
    let id = s.headed("1A01");
    assert_eq!(s.train(id).status, TrainStatus::Dwelling);
    let told = "06:01:00 WARNING: 1A01 can't depart because there is a train in front at Ashfield";
    assert_eq!(saying(&s.log_texts(), "depart"), [told]);

    s.handle(SimCommand::TakeControl { train_id: ahead });
    s.handle(SimCommand::RemoveTrain { train_id: ahead });
    s.advance(5.0);
    assert!(s.train(id).speed > 0.0);
    let told = "1A01 departed from Ashfield 1 minute late";
    assert_eq!(saying(&s.log_texts(), told).len(), 1);
}

#[test]
fn a_train_is_kept_out_while_the_first_cell_inside_is_taken() {
    let actions = vec![start("06:00", 0, 1), finish_exit("06:10", 6)];
    let mut s = running_with(&line("X-----X"), vec![service("1A01", actions)]);
    let inside = add_standing(&mut s, 1, 2);
    s.advance(10.0);
    assert_eq!(headcodes(&s), ["9Z99"]);
    let log = s.log_texts();
    assert_eq!(saying(&log, "its start position is occupied").len(), 1);
    s.train_mut(inside).status = TrainStatus::Running;
    s.advance(20.0);
    let id = s.headed("1A01");
    assert_eq!(s.train(id).status, TrainStatus::Running);
}

/// A train on the loop's upper track, which joins the main line at (5,0), where
/// the points lie along the main line.
fn on_loop() -> (Session, TrainId) {
    let mut s = running(&passing_loop());
    let id = s.add_train(cell(3, 1), cell(4, 1));
    (s, id)
}

fn derailed() -> (Session, TrainId) {
    let (mut s, id) = on_loop();
    s.advance(60.0);
    assert_eq!(s.train(id).status, TrainStatus::Derailed);
    (s, id)
}

#[test]
fn points_against_a_train_derail_it_once_it_is_on_them() {
    let (mut s, id) = derailed();
    assert_eq!(s.train(id).speed, 0.0);
    assert_eq!(s.front_cell(id), cell(5, 0));
    let front = *s.train(id).segs.last().unwrap();
    assert_eq!(s.train(id).front_m, seg_length(s.graph(), front));
    assert_eq!(s.state().counters.derailments, 1.0);
    assert_eq!(s.state().counters.crashed_trains, 0.0);
    let log = s.log_texts();
    assert_eq!(log.len(), 1);
    assert!(log[0].contains("DERAILMENT: 1A01 DERAILED at (5, 0)"));
    let view = &s.view().trains[0];
    assert_eq!(view.status, TrainStatus::Derailed);
    assert_eq!(view.next, "derailed");
}

#[test]
fn points_thrown_let_a_train_through() {
    let (mut s, _) = on_loop();
    throw_points(&mut s, 5);
    s.advance(200.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().counters.derailments, 0.0);
}

#[test]
fn points_never_derail_a_train_that_comes_at_them_the_other_way() {
    for thrown in [false, true] {
        let mut s = running(&passing_loop());
        if thrown {
            throw_points(&mut s, 5);
            throw_points(&mut s, 2);
        }
        s.add_train(cell(7, 0), cell(6, 0));
        s.advance(200.0);
        assert!(s.state().trains.is_empty(), "thrown: {thrown}");
        assert_eq!(s.state().counters.derailments, 0.0);
    }
}

#[test]
fn a_derailed_train_can_only_be_removed() {
    let (mut s, train_id) = derailed();
    let refused = CommandResult::refused("Derailed trains cannot be controlled.");
    assert_eq!(s.handle(SimCommand::TakeControl { train_id }), refused);
    let removed = s.handle(SimCommand::RemoveTrain { train_id });
    assert_eq!(removed, CommandResult::done());
    assert!(s.state().trains.is_empty());
}

#[test]
fn a_derailed_train_can_be_run_into() {
    let (mut s, id) = derailed();
    let other = s.add_train(cell(2, 0), cell(3, 0));
    s.advance(60.0);
    assert_eq!(s.train(id).status, TrainStatus::Crashed);
    assert_eq!(s.train(other).status, TrainStatus::Crashed);
}

#[test]
fn points_against_it_keep_a_service_from_starting_on_them() {
    let start = Action::StartNew(StartNew {
        warning: None,
        time: t("06:00"),
        rear: cell(4, 1),
        front: cell(5, 0),
        signaller_control: None,
    });
    let services = vec![service("1A01", vec![start, finish_exit("06:10", 7)])];
    let mut s = running_with(&passing_loop(), services);
    s.advance(10.0);
    assert!(s.state().trains.is_empty());
    let log = s.log_texts();
    assert!(!saying(&log, "the points there are set against it").is_empty());
    throw_points(&mut s, 5);
    s.advance(1.0);
    assert_eq!(s.state().trains.len(), 1);
}

#[test]
fn the_signaller_can_step_a_train_onto_points_against_it() {
    let (mut s, train_id) = on_loop();
    s.handle(SimCommand::TakeControl { train_id });
    let stepped = s.handle(SimCommand::StepForward { train_id });
    assert_eq!(stepped, CommandResult::done());
    s.advance(120.0);
    assert_eq!(s.front_cell(train_id), cell(5, 0));
    // It has stopped at the end of them, so it derails when it next moves.
    assert_eq!(s.train(train_id).status, TrainStatus::Waiting);
    s.handle(SimCommand::MoveForwards { train_id });
    s.advance(5.0);
    assert_eq!(s.train(train_id).status, TrainStatus::Derailed);
}

fn at_speed(start_speed_kmh: f64) -> TrainSpec {
    TrainSpec {
        start_speed_kmh,
        ..TRAIN
    }
}

fn unpowered(start_speed_kmh: f64) -> TrainSpec {
    TrainSpec {
        power_kw: 0.0,
        ..at_speed(start_speed_kmh)
    }
}

#[test]
fn buffers_wreck_a_train_too_fast_to_stop_at_them() {
    let mut s = running(&line("X------]"));
    let id = s.add_train_as(cell(5, 0), cell(6, 0), &at_speed(120.0));
    s.advance(20.0);
    assert_eq!(s.train(id).status, TrainStatus::Crashed);
    assert_eq!(s.state().counters.crashed_trains, 1.0);
    let log = s.log_texts();
    assert_eq!(saying(&log, "1A01 CRASHED INTO BUFFERS at (7, 0)").len(), 1);
}

fn without_power(tokens: &str, start_speed_kmh: f64) -> (Session, TrainId) {
    let mut s = running(&line(tokens));
    let id = s.add_train_as(cell(1, 0), cell(2, 0), &unpowered(start_speed_kmh));
    (s, id)
}

#[test]
fn a_train_without_power_comes_to_a_stand_and_cannot_be_told_to_move() {
    let (mut s, train_id) = without_power(&format!("X{}X", "-".repeat(40)), 72.0);
    s.advance(100.0);
    assert!(close(s.train(train_id).speed, 17.0));
    s.train_mut(train_id).speed = 1.0;
    s.advance(40.0);
    let train = s.train(train_id);
    assert_eq!((train.speed, train.status), (0.0, TrainStatus::Waiting));
    assert_eq!(train.wait, Some(WaitReason::Power));

    s.handle(SimCommand::TakeControl { train_id });
    let refused = CommandResult::refused("The train has no power.");
    for order in [
        SimCommand::MoveForwards { train_id },
        SimCommand::StepForward { train_id },
    ] {
        assert_eq!(s.handle(order), refused);
    }
    assert_eq!(s.train(train_id).wait, Some(WaitReason::Power));
}

#[test]
fn a_train_without_power_still_brakes_for_a_red_signal() {
    let (mut s, id) = without_power("X-------->--X", 72.0);
    s.advance(120.0);
    assert_eq!(s.train(id).speed, 0.0);
    assert_eq!(s.train(id).wait, Some(WaitReason::Power));
    assert_eq!(s.state().counters.spads, 0.0);
}

#[test]
fn a_train_without_power_is_not_left_half_off_the_railway() {
    let (mut s, id) = without_power("X---X", 5.0);
    s.train_mut(id).speed = 3.5;
    s.advance(600.0);
    assert!(s.state().trains.is_empty());
}

#[test]
fn a_train_without_power_cannot_leave_a_platform() {
    let map = named_line("X-PP---X", &[(&[2, 3], "Ashfield")]);
    let actions = vec![
        start("06:00", 2, 3),
        depart("Ashfield", "06:01"),
        finish_exit("06:10", 7),
    ];
    let weak = Service {
        train: Some(unpowered(0.0)),
        ..service("1A01", actions)
    };
    let (s, log) = run_log(&map, vec![weak], 300.0);
    let id = s.headed("1A01");
    assert_eq!(s.train(id).status, TrainStatus::Dwelling);
    assert_eq!(s.state().counters.late_deps, 0.0);
    let told = "06:01:00 WARNING: 1A01 can't depart because it has no power at Ashfield";
    assert_eq!(saying(&log, "depart"), [told]);
}

#[test]
fn a_saved_session_keeps_a_derailed_train() {
    let (s, id) = derailed();
    let saved = serde_json::to_value(s.snapshot()).unwrap();
    let state = parse_engine_snapshot(saved).unwrap().state;
    assert_eq!(state.trains[id].status, TrainStatus::Derailed);
    assert_eq!(state.counters.derailments, 1.0);
}
