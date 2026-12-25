//! Actions skipped, and follow-on services taken early.

use rail_core::map::RailMap;
use rail_core::timetable::{Action, FinishShuttleNewService, Service, StartFromShuttle};

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;
use crate::types::SimCommand::*;
use crate::types::{TrainId, TrainStatus};

fn two_stations() -> RailMap {
    named_line("X--P--P--X", &[(&[3], "Ashfield"), (&[6], "Barton")])
}

fn run_1a01(services: Vec<Service>, seconds: f64) -> (Session, TrainId) {
    let s = run_for(&two_stations(), services, seconds);
    let id = s.headed("1A01");
    (s, id)
}

fn at(s: &Session, id: TrainId) -> Option<&str> {
    s.train(id).working.at.as_deref()
}

fn follow_on(s: &Session) -> Option<String> {
    s.view().trains[0].follow_on_service_ref.clone()
}

#[test]
fn actions_are_skipped_only_when_stopped_on_the_timetable_and_not_to_a_finish() {
    let actions = vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:02", "06:03"),
        stop("Barton", "06:05", "06:06"),
        finish_exit("06:10", 9),
    ];
    let (mut s, train_id) = run_1a01(vec![service("1A01", actions)], 2.0);
    let skip = |to_index| SkipActions { train_id, to_index };
    assert!(s.train(train_id).speed > 0.0);
    let moving = "Train must be stopped before skipping timetabled actions.";
    s.refused(skip(2), moving);

    s.advance(60.0);
    let train = s.train(train_id);
    assert_eq!((train.speed, train.status), (0.0, TrainStatus::Dwelling));
    s.take_control(train_id);
    let control = "Restore timetable control before skipping timetabled actions.";
    s.refused(skip(2), control);
    s.order(RestoreTimetable { train_id });

    s.refused(skip(3), "Cannot skip directly to a finish action.");
    s.order(skip(2));
    assert_eq!(s.train(train_id).working.index, 2);
    s.refused(skip(1), "Invalid timetable step to skip to.");
}

/// 1A01 dwells at Ashfield, booked to reverse there and again at Barton.
fn dwelling_at_ashfield() -> (Session, TrainId) {
    let actions = vec![
        start("06:00", 2, 3),
        depart("Ashfield", "06:30"),
        change_direction("06:01"),
        arrive("Barton", "06:40"),
        change_direction("06:41"),
        finish_exit("06:50", 0),
    ];
    let (s, id) = run_1a01(vec![service("1A01", actions)], 1.0);
    assert_eq!(s.train(id).status, TrainStatus::Dwelling);
    (s, id)
}

#[test]
fn an_action_skipped_to_is_carried_out_where_the_train_stands() {
    let (mut s, train_id) = dwelling_at_ashfield();
    let to_index = 2;
    s.order(SkipActions { train_id, to_index });
    assert_eq!(s.train(train_id).status, TrainStatus::Dwelling);
    assert_eq!(at(&s, train_id), Some("Ashfield"));

    s.advance(65.0);
    let log = s.log_texts().join("\n");
    assert!(log.contains("1A01 changed direction at Ashfield"), "{log}");
    assert_eq!(s.train(train_id).working.index, 3);
}

#[test]
fn an_action_booked_at_a_later_stop_is_not_skipped_to() {
    let (mut s, train_id) = dwelling_at_ashfield();
    let to_index = 4;
    let elsewhere = "That action happens at Barton, and the train is not standing there.";
    s.refused(SkipActions { train_id, to_index }, elsewhere);
    assert_eq!(s.train(train_id).working.index, 1);
    assert_eq!(s.train(train_id).status, TrainStatus::Dwelling);
}

#[test]
fn a_train_takes_its_follow_on_service_early_at_a_stop_both_make() {
    let first = service(
        "1A01",
        vec![
            start("06:00", 2, 3),
            stop("Ashfield", "06:00", "06:02"),
            stop("Barton", "06:05", "06:06"),
            finish_new_service("06:10", "2B99"),
        ],
    );
    let mut second = takeover(
        "2B99",
        vec![
            start_new_service("06:10", "1A01"),
            stop("Ashfield", "06:14", "06:15"),
            finish_exit("06:20", 9),
        ],
    );
    second.description = Some("Return service".to_owned());
    let (mut s, train_id) = run_1a01(vec![first, second], 1.0);
    s.drain_timetables();
    assert_eq!(at(&s, train_id), Some("Ashfield"));
    assert_eq!(follow_on(&s).as_deref(), Some("2B99"));

    for (text, kept) in [
        ("  Hold for path  ", Some("Hold for path".to_owned())),
        ("   ", None),
    ] {
        let reminder = Some(text.to_owned());
        s.order(SetReminder { train_id, reminder });
        assert_eq!(s.view().trains[0].reminder, kept);
    }

    s.take_control(train_id);
    let control = "Restore timetable control before becoming the follow-on service.";
    s.refused(BecomeNewService { train_id }, control);
    s.order(RestoreTimetable { train_id });

    s.order(BecomeNewService { train_id });
    let train = s.train(train_id);
    assert_eq!(train.headcode, "2B99");
    assert_eq!(train.description, "Return service");
    assert_eq!(train.working.service, "2B99");
    assert_eq!(train.working.index, 1);
    assert_eq!(train.status, TrainStatus::Dwelling);
    assert_eq!(at(&s, train_id), Some("Ashfield"));
    assert_eq!(s.state().runs.len(), 1);
    assert!(s.drain_timetables().contains_key(&train_id));
}

#[test]
fn a_follow_on_that_does_not_call_here_is_not_taken_early() {
    let services = vec![
        service(
            "1A01",
            vec![
                start("06:00", 2, 3),
                stop("Ashfield", "06:00", "06:02"),
                finish_new_service("06:10", "2B99"),
            ],
        ),
        takeover(
            "2B99",
            vec![
                start_new_service("06:10", "1A01"),
                stop("Barton", "06:14", "06:15"),
                finish_exit("06:20", 9),
            ],
        ),
    ];
    let (mut s, train_id) = run_1a01(services, 1.0);
    assert_eq!(follow_on(&s), None);
    let elsewhere = "Follow-on service 2B99 does not call at Ashfield.";
    s.refused(BecomeNewService { train_id }, elsewhere);
}

#[test]
fn a_train_that_turns_short_reverses_for_the_reversal_it_skips() {
    let services = vec![
        service(
            "1A01",
            vec![
                start("06:00", 2, 3),
                stop("Ashfield", "06:00", "06:02"),
                stop("Barton", "06:05", "06:06"),
                change_direction("06:07"),
                finish_new_service("06:08", "2B99"),
            ],
        ),
        takeover(
            "2B99",
            vec![
                start_new_service("06:08", "1A01"),
                stop("Ashfield", "06:10", "06:11"),
                finish_exit("06:15", 0),
            ],
        ),
    ];
    let (mut s, train_id) = run_1a01(services, 1.0);
    assert_eq!(s.front_cell(train_id), cell(3, 0));
    s.order(BecomeNewService { train_id });
    assert_eq!(s.train(train_id).headcode, "2B99");
    assert_eq!(s.front_cell(train_id), cell(2, 0));

    s.advance(720.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().counters.unexpected_exits, 0.0);
}

#[test]
fn a_shuttle_takes_its_next_repeat_and_then_its_last_service_early() {
    let finish = Action::FinishShuttleNewService(FinishShuttleNewService {
        warning: None,
        time: t("06:10"),
        next_ref: "2B99".to_owned(),
        other_ref: "1A01".to_owned(),
    });
    let shuttle = service(
        "1A01",
        vec![
            start_shuttle(2, 3, "1A01"),
            stop("Ashfield", "06:00", "06:05"),
            stop("Barton", "06:08", "06:09"),
            finish,
        ],
    );
    let from_shuttle = Action::StartFromShuttle(StartFromShuttle {
        warning: None,
        time: t("06:20"),
        from_ref: "1A01".to_owned(),
    });
    let last = takeover(
        "2B99",
        vec![
            from_shuttle,
            stop("Ashfield", "06:20", "06:21"),
            finish_exit("06:25", 9),
        ],
    );
    let (mut s, train_id) = run_1a01(vec![repeated(shuttle, 10.0, 1, 1), last], 1.0);
    for (headcode, service, repeat) in [("1A02", "1A01", 1), ("2B99", "2B99", 0)] {
        assert_eq!(follow_on(&s).as_deref(), Some(headcode));
        s.order(BecomeNewService { train_id });
        let train = s.train(train_id);
        assert_eq!(train.headcode, headcode);
        assert_eq!(train.working.service, service);
        assert_eq!(train.working.repeat, repeat);
    }
}

#[test]
fn a_train_that_has_finished_its_timetable_is_not_sent_on_with_it() {
    let map = named_line("X--PP]", &[(&[3, 4], "Ashfield")]);
    let services = vec![service("1A01", vec![start("06:00", 3, 4), remain_here()])];
    let mut s = run_for(&map, services, 60.0);
    let train_id = s.headed("1A01");
    assert!(s.train(train_id).working.done);

    let finished = "Train has already finished its timetable.";
    let to_index = 1;
    s.refused(SkipActions { train_id, to_index }, finished);
    s.refused(BecomeNewService { train_id }, finished);
    s.take_control(train_id);
    let finished = "Train has finished its timetable.";
    s.refused(RestoreTimetable { train_id }, finished);
}
