//! Taking a train over, driving it, and giving it back.

use rail_core::timetable::TrainSpec;

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;
use crate::types::SimCommand::*;
use crate::types::{RouteKind, RunStatus, SignallerOrder, TrainControl, TrainId};
use crate::types::{TrainStatus, WaitReason};

fn order_of(s: &Session, id: TrainId) -> Option<SignallerOrder> {
    match s.train(id).control {
        TrainControl::Signaller { order, .. } => Some(order),
        TrainControl::Timetable => None,
    }
}

fn can_restore(s: &Session) -> bool {
    s.view().trains[0].can_restore_timetable
}

fn assert_waits(s: &Session, id: TrainId, wait: WaitReason) {
    let train = s.train(id);
    assert_eq!(
        (train.speed, train.status, train.wait),
        (0.0, TrainStatus::Waiting, Some(wait))
    );
}

fn assert_stands_at(s: &Session, id: TrainId, location: &str) {
    let train = s.train(id);
    assert_eq!(train.status, TrainStatus::Dwelling);
    assert_eq!(train.working.at.as_deref(), Some(location));
}

/// One element forward, and to a stand.
fn step(s: &mut Session, train_id: TrainId) {
    s.order(StepForward { train_id });
    s.advance(35.0);
    assert_eq!(s.train(train_id).speed, 0.0);
}

#[test]
fn a_moving_train_is_taken_over_stopped_moved_and_given_back() {
    let map = named_line("X--P--X", &[(&[3], "Ashfield")]);
    let mut booked = service(
        "1A01",
        vec![
            start("06:00", 0, 1),
            stop("Ashfield", "06:05", "06:06"),
            finish_exit("06:10", 6),
        ],
    );
    booked.train = Some(TrainSpec {
        start_speed_kmh: 60.0,
        signaller_speed_kmh: Some(40.0),
        ..TRAIN
    });
    let mut s = run_for(&map, vec![booked], 1.0);
    let train_id = s.headed("1A01");
    assert_eq!(s.train(train_id).status, TrainStatus::Running);

    s.take_control(train_id);
    let taken = TrainControl::Signaller {
        order: SignallerOrder::Move,
        restore_location: None,
        allowed_red_signal_node: None,
    };
    assert_eq!(s.train(train_id).control, taken);
    let again = "Train is already under signaller control.";
    s.refused(TakeControl { train_id }, again);

    // It keeps moving, no faster than 40 km/h, and runs past its stop.
    s.advance(15.0);
    let speed = s.train(train_id).speed;
    assert!(speed > 5.0 && speed * 3.6 <= 40.1, "{speed}");
    let moving = "Train must be stopped before restoring timetable control.";
    s.refused(RestoreTimetable { train_id }, moving);

    s.order(Stop { train_id });
    s.advance(25.0);
    assert_waits(&s, train_id, WaitReason::Signaller);

    s.order(MoveForwards { train_id });
    s.advance(5.0);
    assert!(s.train(train_id).speed > 1.0);
    s.order(Stop { train_id });
    s.advance(25.0);
    assert_eq!(s.train(train_id).speed, 0.0);

    s.order(RestoreTimetable { train_id });
    let train = s.train(train_id);
    assert_eq!(
        (&train.control, train.wait),
        (&TrainControl::Timetable, None)
    );
    let already = "Train is already under timetable control.";
    s.refused(RestoreTimetable { train_id }, already);
}

#[test]
fn a_train_taken_over_at_a_station_is_given_back_only_there() {
    let map = named_line("X--P--P--X", &[(&[3], "Ashfield"), (&[6], "Barton")]);
    let actions = vec![
        start("06:00", 2, 3),
        stop("Ashfield", "06:00", "06:05"),
        stop("Barton", "06:08", "06:09"),
        finish_exit("06:15", 9),
    ];
    let mut s = run_for(&map, vec![service("1A01", actions)], 1.0);
    let train_id = s.headed("1A01");
    assert_eq!(s.train(train_id).working.at.as_deref(), Some("Ashfield"));
    s.take_control(train_id);
    assert!(can_restore(&s));

    step(&mut s, train_id);
    step(&mut s, train_id);
    assert_eq!(s.front_cell(train_id), cell(5, 0));
    assert_eq!(s.train(train_id).segs.len(), 2);
    assert!(!can_restore(&s));
    let away = "Return train to Ashfield before restoring timetable control.";
    s.refused(RestoreTimetable { train_id }, away);

    // Back past Ashfield, and round again to stand in it as before.
    s.order(ChangeDirection { train_id });
    step(&mut s, train_id);
    assert_eq!(s.front_cell(train_id), cell(3, 0));
    step(&mut s, train_id);
    assert_eq!(s.front_cell(train_id), cell(2, 0));
    s.order(ChangeDirection { train_id });
    assert_eq!(s.front_cell(train_id), cell(3, 0));
    s.order(RestoreTimetable { train_id });
    assert_eq!(s.train(train_id).status, TrainStatus::Dwelling);
}

/// 1A01 is driven into Ashfield until something stops it, then given back.
fn assert_arrives_when_given_back(tokens: &str, blocked_by: Option<i32>) {
    let mut map = line(tokens);
    let platform: Vec<i32> = (0..)
        .zip(tokens.chars())
        .filter_map(|(gx, token)| matches!(token, 'P' | ']').then_some(gx))
        .collect();
    for &gx in &platform {
        let track = track_at(&map, gx, 0);
        map.set_platform1(track, true);
    }
    name_cells(&mut map, &platform, 0, "Ashfield");
    let actions = vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:02", "06:30"),
        remain_here(),
    ];
    let mut s = run_for(&map, vec![service("1A01", actions)], 1.0);
    let train_id = s.headed("1A01");
    if let Some(gx) = blocked_by {
        let other = s.add_train(cell(gx, 0), cell(gx + 1, 0));
        s.take_control(other);
    }
    s.take_control(train_id);
    s.order(MoveForwards { train_id });
    s.advance(120.0);
    assert_eq!(s.train(train_id).speed, 0.0);
    assert!(s.front_cell(train_id).gx >= platform[0]);
    s.order(RestoreTimetable { train_id });
    s.advance(1.0);
    assert_stands_at(&s, train_id, "Ashfield");
}

#[test]
fn a_train_driven_into_its_platform_arrives_when_given_back() {
    for (tokens, blocked_by) in [
        ("X--PP>--X", None),
        ("X--P>P--X", None),
        ("X--PP]", None),
        ("X--PPPP--X", Some(5)),
    ] {
        assert_arrives_when_given_back(tokens, blocked_by);
    }
}

#[test]
fn a_train_driven_away_forgets_the_station_it_was_created_at() {
    let names: &[(&[i32], &str)] = &[(&[3], "Ashfield"), (&[8], "Barton")];
    let actions = vec![
        start_controlled(2, 3),
        stop("Barton", "06:05", "06:30"),
        finish_exit("06:35", 11),
    ];
    let services = vec![service("1A01", actions)];
    let mut s = run_for(&named_line("X--P----P--X", names), services, 1.0);
    let train_id = s.headed("1A01");
    assert_eq!(s.train(train_id).working.at.as_deref(), Some("Ashfield"));

    step(&mut s, train_id);
    step(&mut s, train_id);
    assert_eq!(s.front_cell(train_id), cell(5, 0));
    s.order(RestoreTimetable { train_id });
    let working = &s.train(train_id).working;
    assert_eq!(
        (&working.at, working.arrived_at, working.release_at),
        (&None, None, None)
    );

    s.advance(180.0);
    assert_stands_at(&s, train_id, "Barton");
}

#[test]
fn a_train_may_start_under_signaller_control_on_the_track_or_at_an_exit() {
    let map = named_line("X--P--X", &[(&[3], "Ashfield")]);
    let services = vec![
        service(
            "1A01",
            vec![start_controlled(2, 3), finish_exit("06:10", 6)],
        ),
        service(
            "1B02",
            vec![start_controlled(0, 1), finish_exit("06:12", 6)],
        ),
    ];
    let mut s = run_for(&map, services, 1.0);
    let (on_track, from_exit) = (s.headed("1A01"), s.headed("1B02"));
    assert_eq!(order_of(&s, on_track), Some(SignallerOrder::Stop));
    assert_waits(&s, on_track, WaitReason::Signaller);
    s.advance(5.0);
    assert_eq!(s.train(on_track).speed, 0.0);
    assert_eq!(order_of(&s, from_exit), Some(SignallerOrder::Move));
    assert!(!s.train(from_exit).segs.is_empty());
}

#[test]
fn a_train_steps_one_element_but_not_past_a_red_signal() {
    let mut s = session(&line("X-->--X"));
    let train_id = s.add_train(cell(1, 0), cell(2, 0));
    s.order(Run);
    let control = "Take signaller control before stopping the train.";
    s.refused(Stop { train_id }, control);
    let control = "Take signaller control before stepping forward.";
    s.refused(StepForward { train_id }, control);
    s.advance(15.0);
    assert_waits(&s, train_id, WaitReason::Signal);

    s.take_control(train_id);
    let red = "Cannot step forward past a red signal.";
    s.refused(StepForward { train_id }, red);

    s.set_route(3, 6, RouteKind::Preferred);
    s.advance(1.0);
    assert_eq!(s.train(train_id).wait, Some(WaitReason::Signaller));
    assert_eq!(s.front_cell(train_id), cell(2, 0));
    s.order(StepForward { train_id });
    s.advance(40.0);
    assert_eq!(s.front_cell(train_id), cell(3, 0));
    assert_waits(&s, train_id, WaitReason::Signaller);
    assert_eq!(order_of(&s, train_id), Some(SignallerOrder::Stop));
}

#[test]
fn a_train_told_to_pass_a_red_signal_is_not_a_spad() {
    let mut s = session(&line("X-->--X"));
    let train_id = s.add_train(cell(1, 0), cell(2, 0));
    s.order(Run);
    s.advance(15.0);
    assert_waits(&s, train_id, WaitReason::Signal);
    let control = "Take signaller control before passing a red signal.";
    s.refused(PassRed { train_id }, control);

    s.take_control(train_id);
    assert_eq!(s.train(train_id).wait, Some(WaitReason::Signal));
    s.order(PassRed { train_id });
    s.advance(20.0);
    assert_eq!(s.state().counters.spads, 0.0);
    assert!(s.front_cell(train_id).gx >= 3);

    s.order(Stop { train_id });
    s.advance(25.0);
    let no_red = "Train is not stopped at a red signal.";
    s.refused(PassRed { train_id }, no_red);
}

#[test]
fn a_train_turned_to_face_a_red_signal_waits_for_it() {
    let mut s = session(&line("X--<--X"));
    let train_id = s.add_train(cell(4, 0), cell(5, 0));
    s.order(Run);
    s.take_control(train_id);
    s.order(Stop { train_id });
    s.advance(25.0);
    assert_waits(&s, train_id, WaitReason::Signaller);

    s.order(ChangeDirection { train_id });
    s.advance(1.0);
    assert_eq!(s.train(train_id).wait, Some(WaitReason::Signal));
    s.order(PassRed { train_id });
}

#[test]
fn only_a_standing_train_under_signaller_control_is_removed() {
    let map = named_line("X--P--X", &[(&[3], "Ashfield")]);
    let services = vec![service("1A01", vec![start("06:00", 0, 1), remain_here()])];
    let mut s = run_for(&map, services, 2.0);
    let train_id = s.headed("1A01");
    assert!(s.train(train_id).speed > 0.0);
    let control = "Take signaller control before removing a train.";
    s.refused(RemoveTrain { train_id }, control);
    s.take_control(train_id);
    let moving = "Train must be stopped before removing it from the railway.";
    s.refused(RemoveTrain { train_id }, moving);

    s.order(Stop { train_id });
    s.advance(25.0);
    s.order(RemoveTrain { train_id });
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().runs[0].status, RunStatus::Done);
}

#[test]
fn a_train_is_not_stepped_into_the_one_ahead() {
    let mut s = session(&line("X------X"));
    let ahead = s.add_train(cell(4, 0), cell(5, 0));
    let behind = s.add_train(cell(2, 0), cell(3, 0));
    s.take_control(ahead);
    s.take_control(behind);
    let occupied = "Track ahead is occupied by another train.";
    s.refused(StepForward { train_id: behind }, occupied);
}

#[test]
fn a_call_on_is_withdrawn_when_the_signaller_takes_the_train() {
    let map = named_line("X->-PPPP]", &[(&[4, 5, 6, 7], "Bay")]);
    let services = vec![
        service(
            "1A01",
            vec![
                start("06:00", 6, 7),
                joined_by("06:00", "2B02"),
                remain_here(),
            ],
        ),
        service(
            "2B02",
            vec![
                start("06:00", 0, 1),
                arrive("Bay", "06:00"),
                finish_join("06:00", "1A01"),
            ],
        ),
    ];
    let mut s = run_for(&map, services, 60.0);
    s.order(CallOn { at: cell(2, 0) });
    assert_eq!(s.state().calling_on_signals.len(), 1);

    let called = s.headed("2B02");
    s.take_control(called);
    assert!(s.state().calling_on_signals.is_empty());
    assert_eq!(s.train(called).allowed_call_on_node, None);
}
