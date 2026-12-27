use rail_core::map::RailMap;
use rail_core::timetable::{
    Action, ChangeDescription, ChangeDirection, ChangeMaxSpeed, FinishShuttleNewService,
    FinishShuttleRemainHere, FinishToShuttle, Pass, Service, StartFromShuttle, StartNewShuttle,
    StartShuttle,
};

use crate::clock::SIM_DT;
use crate::engine::EngineOptions;
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{Session, cell, line, service, session_with, t, timetable};
use crate::service_index::index_services;
use crate::timetable::{run_due, timetable_entries};
use crate::types::TrainTimetableState::{Done, Next, Upcoming};
use crate::types::{
    CommandResult, RouteKind, RunStatus, ServiceRun, SimCommand, TrainId, TrainTimetableRow,
};
use crate::view_types::{ExitArrivalView, UpcomingTrainView};

const HOUR: f64 = 3600.0;

/// Exits at 0 and 6, platforms Ashfield at 2 and Barton at 4.
fn two_stations() -> RailMap {
    named_line("X-P-P-X", &[(&[2], "Ashfield"), (&[4], "Barton")])
}

/// Exit at 0, a two-cell terminus platform at 3 and 4, buffers at 5.
fn terminus() -> RailMap {
    named_line("X--PP]", &[(&[3, 4], "Terminus")])
}

fn bay() -> RailMap {
    named_line("XPPPP]", &[(&[1, 2, 3, 4], "Bay")])
}

fn reverses(time: &str) -> Action {
    Action::ChangeDirection(ChangeDirection {
        warning: None,
        time: t(time),
    })
}

/// 1A01 into the terminus and 2B01 back out.
fn turnaround() -> Vec<Service> {
    vec![
        service(
            "1A01",
            vec![
                start("06:00", 0, 1),
                arrive("Terminus", "06:03"),
                finish_new_service("06:05", "2B01"),
            ],
        ),
        takeover(
            "2B01",
            vec![
                start_new_service("06:05", "1A01"),
                reverses("06:06"),
                depart("Terminus", "06:08"),
                finish_exit("06:12", 0),
            ],
        ),
    ]
}

#[test]
fn a_through_service_enters_calls_and_leaves_on_time() {
    let actions = vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:01", "06:02"),
        stop("Barton", "06:03", "06:04"),
        finish_exit("06:05", 6),
    ];
    let (s, log) = run_log(&two_stations(), vec![service("1A01", actions)], HOUR);
    assert_eq!(
        log,
        [
            "06:00:00: 1A01 entered railway at (0, 0)",
            "06:00:27: 1A01 arrived at Ashfield on time",
            "06:02:00: 1A01 departed from Ashfield on time",
            "06:02:21: 1A01 arrived at Barton on time",
            "06:04:00: 1A01 departed from Barton on time",
            "06:04:28: 1A01 left railway at (6, 0) on time",
        ]
    );
    assert!(s.state().trains.is_empty());
    let counters = &s.state().counters;
    assert_eq!(counters.on_time_arrivals, 2.0);
    assert_eq!(counters.on_time_deps, 2.0);
    assert_eq!(counters.on_time_exits, 1.0);
    assert_eq!(s.state().runs[0].status, RunStatus::Done);
}

#[test]
fn a_train_passes_where_it_is_booked_to() {
    let pass = Action::Pass(Pass {
        warning: None,
        time: t("06:00"),
        location: "Ashfield".to_owned(),
    });
    let actions = vec![start("06:00", 0, 1), pass, finish_exit("06:05", 6)];
    let (_, log) = run_log(&two_stations(), vec![service("1A01", actions)], HOUR);
    assert!(log[1].ends_with("1A01 passed Ashfield on time"), "{log:?}");
}

#[test]
fn a_stop_run_past_is_missed() {
    let actions = vec![
        start("06:00", 0, 1),
        stop("Barton", "06:03", "06:04"),
        stop("Ashfield", "06:05", "06:06"),
        finish_exit("06:10", 6),
    ];
    let (s, log) = run_log(&two_stations(), vec![service("1A01", actions)], HOUR);
    assert_eq!(log[0], "06:00:00: 1A01 entered railway at (0, 0)");
    assert!(!saying(&log, "ERROR: 1A01 missed its stop at Barton").is_empty());
    assert_eq!(s.state().counters.missed_stops, 1.0);
}

#[test]
fn leaving_by_an_exit_not_booked_is_counted() {
    let actions = vec![start("06:00", 0, 1), finish_exit("06:05", 0)];
    let (s, _) = run_log(&two_stations(), vec![service("1A01", actions)], HOUR);
    assert_eq!(s.state().counters.incorrect_exits, 1.0);
}

#[test]
fn a_train_turns_round_at_a_terminus_as_its_next_service() {
    let (s, log) = run_log(&terminus(), turnaround(), HOUR);
    assert_eq!(
        log,
        [
            "06:00:00: 1A01 entered railway at (0, 0)",
            "06:00:37: 1A01 arrived at Terminus 2 minutes early",
            "06:05:00: 1A01 became new service 2B01 at Terminus",
            "06:06:00: 2B01 changed direction at Terminus",
            "06:08:00: 2B01 departed from Terminus on time",
            "06:08:33: 2B01 left railway at (0, 0) 3 minutes early",
        ]
    );
    assert!(s.state().trains.is_empty());
}

#[test]
fn a_turnaround_leaves_no_route_to_refuse_the_next_arrival() {
    let map = named_line("X->--PP-]", &[(&[5, 6], "Terminus")]);
    let mut s = session_with(&map, timetable(turnaround()));
    s.set_route(2, 8, RouteKind::Preferred);
    s.handle(SimCommand::Run);
    s.advance(300.0);
    // The train stands short of the buffers, so the route still holds the cells ahead of it.
    assert_eq!(front_of(&s, "1A01"), 6);
    let held: Vec<i32> = s.view().routes[0].segs.iter().map(|seg| seg.gx).collect();
    assert_eq!(held, [7, 8]);

    s.advance(HOUR);
    assert!(s.state().trains.is_empty());
    assert!(s.view().routes.is_empty());
    s.set_route(2, 8, RouteKind::Preferred);
}

#[test]
fn a_train_starting_in_the_platform_keeps_the_least_gap() {
    let actions = vec![
        start("06:00", 3, 4),
        depart("Terminus", "06:00"),
        remain_here(),
    ];
    let (_, log) = run_log(&terminus(), vec![service("1A01", actions)], 120.0);
    assert_eq!(log[0], "06:00:00: 1A01 created at Terminus");
    // Never before 30 s after the last action.
    assert_eq!(log[1], "06:00:30: 1A01 departed from Terminus on time");
}

fn long_refs(s: &Session) -> Vec<Option<String>> {
    let trains = s.view().trains.into_iter();
    trains.map(|train| train.long_service_ref).collect()
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

#[test]
fn a_reference_longer_than_the_headcode_is_sent_with_the_train() {
    for (reference, long) in [("1A01", None), ("5-1A01", some("5-1A01"))] {
        let stays = service(reference, vec![start("06:00", 1, 2), remain_here()]);
        let (s, _) = run_log(&two_stations(), vec![repeated(stays, 10.0, 1, 1)], 5.0);
        assert_eq!(s.view().trains[0].headcode, "1A01");
        let sent = serde_json::to_value(&s.view().trains[0]).unwrap();
        assert_eq!(sent.get("longServiceRef").is_some(), long.is_some());
        assert_eq!(long_refs(&s), [long]);
    }
}

#[test]
fn a_long_reference_ends_with_the_headcode_of_the_repeat() {
    for (step, second) in [(1, "5-1A02"), (0, "5-1A01")] {
        let through = service(
            "5-1A01",
            vec![start("06:00", 0, 1), finish_exit("06:05", 6)],
        );
        let (s, _) = run_log(
            &two_stations(),
            vec![repeated(through, 10.0, step, 1)],
            605.0,
        );
        assert_eq!(s.state().trains.iter().next().unwrap().working.repeat, 1);
        assert_eq!(long_refs(&s), [some(second)]);
    }
}

#[test]
fn a_long_reference_follows_what_the_train_becomes() {
    for (next, after) in [("7-2B01", some("7-2B01")), ("2B01", None)] {
        let first = vec![
            start("06:00", 0, 1),
            arrive("Terminus", "06:03"),
            finish_new_service("06:05", next),
        ];
        let services = vec![
            service("5-1A01", first),
            takeover(
                next,
                vec![start_new_service("06:05", "5-1A01"), remain_here()],
            ),
        ];
        let (mut s, _) = run_log(&terminus(), services, 60.0);
        assert_eq!(long_refs(&s), [some("5-1A01")]);
        s.advance(300.0);
        assert_eq!(long_refs(&s), [after]);
    }
}

#[test]
fn each_repeat_runs_with_its_own_headcode() {
    let through = service("1A01", vec![start("06:00", 0, 1), finish_exit("06:05", 6)]);
    let (_, log) = run_log(&two_stations(), vec![repeated(through, 10.0, 2, 1)], HOUR);
    assert_eq!(
        saying(&log, "entered railway"),
        [
            "06:00:00: 1A01 entered railway at (0, 0)",
            "06:10:00: 1A03 entered railway at (0, 0)",
        ]
    );
}

#[test]
fn a_blocked_entry_waits_and_is_reported_once() {
    let stays = |reference| service(reference, vec![start("06:00", 1, 2), remain_here()]);
    let (s, log) = run_log(&two_stations(), vec![stays("1A01"), stays("1B01")], 300.0);
    assert_eq!(saying(&log, "unable to start").len(), 1);
    assert_eq!(s.state().trains.len(), 1);
}

fn entering_between_signals(rear: i32, front: i32) -> Session {
    let actions = vec![start("06:00", rear, front), finish_exit("06:05", 7)];
    running_with(&line("X->--<-X"), vec![service("1A01", actions)])
}

#[test]
fn a_route_toward_its_exit_holds_an_entry_until_cancelled() {
    let mut s = entering_between_signals(0, 1);
    s.set_route(5, 0, RouteKind::Preferred);
    s.advance(30.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(saying(&s.log_texts(), "unable to start").len(), 1);

    let cancel = SimCommand::CancelRoute {
        at: cell(5, 0),
        lock: false,
    };
    assert_eq!(s.handle(cancel), CommandResult::done());
    s.advance(1.0);
    assert_eq!(s.state().trains.len(), 1);
}

#[test]
fn a_route_through_a_start_holds_it_and_one_from_it_does_not() {
    use RouteKind::{Preferred, Unrestricted};
    let cases = [
        // From the exit it enters by.
        ((0, 1), (0, 2, Preferred), 1.0, 1),
        // Set through where it starts, from further back.
        ((3, 4), (2, 7, Preferred), 30.0, 0),
        // Beginning where it starts.
        ((3, 4), (3, 7, Unrestricted), 1.0, 1),
    ];
    for ((rear, front), (from, to, kind), seconds, trains) in cases {
        let mut s = entering_between_signals(rear, front);
        s.set_route(from, to, kind);
        s.advance(seconds);
        assert_eq!(s.state().trains.len(), trains, "route from {from}");
    }
}

#[test]
fn the_train_list_says_what_each_train_does_next() {
    let actions = vec![
        start("06:00", 3, 4),
        depart("Terminus", "06:05"),
        finish_exit("06:10", 0),
    ];
    let mut s = running_with(&terminus(), vec![service("1A01", actions)]);
    s.advance(1.0);
    let row = |time: &str, label: &str| TrainTimetableRow {
        time: some(time),
        label: label.to_owned(),
        split: None,
    };
    let rows = s.drain_timetables();
    assert_eq!(rows.len(), 1);
    let rows = &rows[&s.headed("1A01")];
    let booked = [
        row("06:00", "start"),
        row("06:05", "dep Terminus"),
        row("06:10", "exit"),
    ];
    assert_eq!(rows[..], booked);

    let shown = |s: &Session| {
        let view = s.view().trains.remove(0);
        let entries = timetable_entries(rows, view.timetable_index, view.working_done, view.status);
        let states: Vec<_> = entries.into_iter().map(|entry| entry.state).collect();
        (view.next, states)
    };
    let leaving = ("dep Terminus 06:05".to_owned(), vec![Done, Next, Upcoming]);
    assert_eq!(shown(&s), leaving);
    assert!(s.drain_timetables().is_empty());
    s.advance(400.0);
    let gone = ("exit 06:10".to_owned(), vec![Done, Done, Next]);
    assert_eq!(shown(&s), gone);
    assert!(s.drain_timetables().is_empty());
}

/// A shuttle that begins in the bay at 06:00 and runs twice.
fn shuttle(finish: Action) -> Service {
    let start = Action::StartNewShuttle(StartNewShuttle {
        warning: None,
        time: t("06:00"),
        rear: cell(1, 0),
        front: cell(2, 0),
        other_ref: "1A01".to_owned(),
    });
    repeated(service("1A01", vec![start, finish]), 10.0, 1, 1)
}

#[test]
fn a_shuttle_brings_one_train_repeats_it_and_terminates() {
    let finish = Action::FinishShuttleRemainHere(FinishShuttleRemainHere {
        warning: None,
        time: t("06:10"),
        other_ref: "1A01".to_owned(),
    });
    let (s, log) = run_log(&bay(), vec![shuttle(finish)], 1500.0);
    assert_eq!(s.state().runs.len(), 1);
    let has = |line: &str| assert_eq!(saying(&log, line), [line]);
    has("06:10:00: 1A01 became new service 1A02 at Bay");
    has("06:20:00: 1A02 terminated at Bay");
    assert_eq!(s.state().trains.len(), 1);
}

#[test]
fn a_feeder_becomes_the_shuttle_it_names() {
    let to_shuttle = Action::FinishToShuttle(FinishToShuttle {
        warning: None,
        time: t("06:00"),
        next_ref: "1A01".to_owned(),
    });
    let starts_shuttle = Action::StartShuttle(StartShuttle {
        warning: None,
        time: t("06:00"),
        from_ref: "1A00".to_owned(),
        other_ref: "1A02".to_owned(),
    });
    let services = vec![
        service("1A00", vec![start("06:00", 1, 2), to_shuttle]),
        takeover(
            "1A01",
            vec![starts_shuttle, depart("Bay", "06:05"), remain_here()],
        ),
    ];
    let (_, log) = run_log(&bay(), services, 120.0);
    let line = "06:00:30: 1A00 became new service 1A01 at Bay";
    assert_eq!(saying(&log, "became"), [line]);
}

#[test]
fn a_shuttle_forms_the_service_after_its_last_repeat() {
    let finish = Action::FinishShuttleNewService(FinishShuttleNewService {
        warning: None,
        time: t("06:10"),
        next_ref: "1B01".to_owned(),
        other_ref: "1A01".to_owned(),
    });
    let starts_shuttle = Action::StartFromShuttle(StartFromShuttle {
        warning: None,
        time: t("06:20"),
        from_ref: "1A01".to_owned(),
    });
    let services = vec![
        shuttle(finish),
        takeover("1B01", vec![starts_shuttle, remain_here()]),
    ];
    let (_, log) = run_log(&bay(), services, 1500.0);
    assert_eq!(
        saying(&log, "became"),
        [
            "06:10:00: 1A01 became new service 1A02 at Bay",
            "06:20:00: 1A02 became new service 1B01 at Bay",
        ]
    );
}

fn arrival(gx: i32, headcode: &str, description: &str, due: &str) -> ExitArrivalView {
    ExitArrivalView {
        gx,
        gy: 0,
        headcode: headcode.to_owned(),
        description: description.to_owned(),
        due: t(due),
    }
}

#[test]
fn arrivals_list_the_earliest_run_to_enter_at_each_exit() {
    let stopper = Service {
        description: some("Ashfield stopper"),
        ..service("1A01", vec![start("06:05", 0, 1)])
    };
    let services = vec![
        service("2B10", vec![start("06:20", 0, 1)]),
        repeated(stopper, 10.0, 2, 2),
        service("1C01", vec![start("06:30", 6, 5)]),
        // why: a start inside the railway is not an arrival at an exit.
        service("5D01", vec![start("06:01", 2, 3)]),
    ];
    let s = session_with(&two_stations(), timetable(services));
    let expected = [
        arrival(0, "1A01", "Ashfield stopper", "06:05"),
        arrival(6, "1C01", "", "06:30"),
    ];
    assert_eq!(s.view().arrivals, expected);
}

#[test]
fn arrivals_move_on_to_the_next_repeat_once_a_train_has_entered() {
    let services = vec![repeated(
        service("1A01", vec![start("06:05", 0, 1)]),
        10.0,
        2,
        1,
    )];
    let mut s = running_with(&two_stations(), services);
    s.advance(360.0);
    assert_eq!(s.view().arrivals, [arrival(0, "1A03", "", "06:15")]);
    s.advance(1200.0);
    assert!(s.view().arrivals.is_empty());
}

#[test]
fn upcoming_lists_every_run_still_to_start_soonest_first_with_its_origin() {
    let stopper = Service {
        description: some("Stopper"),
        ..service("1A01", vec![start("06:05", 0, 1)])
    };
    let services = vec![
        service("2B10", vec![start("06:20", 0, 1), finish_exit("06:30", 6)]),
        stopper,
        // why: a second train at the same entry is listed too.
        service("1A09", vec![start("06:10", 0, 1)]),
        // why: a start inside the railway is listed, under its place's name.
        service("5D01", vec![start("06:01", 2, 3)]),
    ];
    let s = session_with(&two_stations(), timetable(services));
    let upcoming = s.view().upcoming;
    let names: Vec<(&str, &str)> = upcoming
        .iter()
        .map(|u| (u.headcode.as_str(), u.from.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("5D01", "Ashfield"),
            ("1A01", "(0, 0)"),
            ("1A09", "(0, 0)"),
            ("2B10", "(0, 0)"),
        ]
    );
    assert_eq!(
        upcoming[1],
        UpcomingTrainView {
            service_ref: "1A01".to_owned(),
            repeat: 0,
            headcode: "1A01".to_owned(),
            description: "Stopper".to_owned(),
            due: t("06:05"),
            gx: 0,
            gy: 0,
            from: "(0, 0)".to_owned(),
            rows: vec![TrainTimetableRow {
                time: Some("06:05".to_owned()),
                label: "start".to_owned(),
                split: None,
            }],
        }
    );
}

#[test]
fn upcoming_lists_each_repeat_with_its_own_headcode_and_times() {
    let services = vec![repeated(
        service("1A01", vec![start("06:05", 0, 1), finish_exit("06:09", 6)]),
        10.0,
        2,
        1,
    )];
    let s = session_with(&two_stations(), timetable(services));
    let second = &s.view().upcoming[1];
    assert_eq!(second.repeat, 1);
    assert_eq!(second.headcode, "1A03");
    assert_eq!(second.due, t("06:15"));
    assert_eq!(
        second.rows,
        [
            TrainTimetableRow {
                time: Some("06:15".to_owned()),
                label: "start".to_owned(),
                split: None,
            },
            TrainTimetableRow {
                time: Some("06:19".to_owned()),
                label: "exit".to_owned(),
                split: None,
            },
        ]
    );
}

#[test]
fn upcoming_keeps_only_the_soonest_eight() {
    let services = vec![repeated(
        service("1A01", vec![start("06:05", 0, 1)]),
        1.0,
        1,
        30,
    )];
    let s = session_with(&two_stations(), timetable(services));
    let repeats: Vec<i64> = s.view().upcoming.iter().map(|u| u.repeat).collect();
    assert_eq!(repeats, (0..8).collect::<Vec<_>>());
}

#[test]
fn upcoming_is_sent_when_a_run_starts_and_not_on_other_steps() {
    let services = vec![
        service("1A01", vec![start("06:05", 0, 1)]),
        service("1A09", vec![start("06:20", 0, 1)]),
    ];
    let mut s = running_with(&two_stations(), services);
    s.advance(60.0);
    assert!(s.drain_changes().upcoming.is_none());
    s.advance(5.0 * 60.0);
    let sent = s.drain_changes().upcoming.unwrap();
    let headcodes: Vec<&str> = sent.iter().map(|u| u.headcode.as_str()).collect();
    assert_eq!(headcodes, ["1A09"]);
    s.advance(1.0);
    assert!(s.drain_changes().upcoming.is_none());
}

#[test]
fn a_new_description_or_top_speed_takes_effect_where_the_train_stands() {
    let actions = vec![
        start("06:00", 0, 1),
        arrive("Ashfield", "06:01"),
        Action::ChangeDescription(ChangeDescription {
            warning: None,
            time: t("06:02"),
            description: "Stopping train".to_owned(),
        }),
        Action::ChangeMaxSpeed(ChangeMaxSpeed {
            warning: None,
            time: t("06:03"),
            max_speed_kmh: 45.0,
        }),
        depart("Ashfield", "06:30"),
        finish_exit("06:35", 6),
    ];
    let (s, log) = run_log(&two_stations(), vec![service("1A01", actions)], 600.0);
    let train = s.train(s.headed("1A01"));
    assert_eq!(train.description, "Stopping train");
    assert!(close(train.max_speed * 3.6, 45.0));
    assert_eq!(
        saying(&log, "changed"),
        [
            "06:02:00: 1A01 changed its description to 'Stopping train' at Ashfield",
            "06:03:00: 1A01 changed its maximum speed to 45 km/h at Ashfield",
        ]
    );
}

#[test]
fn overdue_runs_stay_pending_while_blocked_and_dispatch_in_order_once_clear() {
    let services = vec![
        service("1X99", vec![start("06:00", 1, 2), remain_here()]),
        service("1A01", vec![start("06:01", 0, 1), finish_exit("06:05", 6)]),
        service("1B01", vec![start("06:02", 0, 1), finish_exit("06:06", 6)]),
    ];
    let mut s = running_with(&two_stations(), services);
    s.advance(180.0);

    let statuses: Vec<RunStatus> = s.state().runs.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [RunStatus::Running, RunStatus::Pending, RunStatus::Pending]
    );
    assert!(s.state().runs[1].blocked_reported);
    assert!(s.state().runs[2].blocked_reported);

    let blocker = TrainId(1);
    assert!(s.handle(SimCommand::TakeControl { train_id: blocker }).ok);
    assert!(s.handle(SimCommand::RemoveTrain { train_id: blocker }).ok);
    s.advance(SIM_DT);
    let statuses: Vec<RunStatus> = s.state().runs.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [RunStatus::Done, RunStatus::Running, RunStatus::Pending]
    );
    assert_eq!(s.state().runs[1].train_id, Some(TrainId(2)));

    s.advance(120.0);
    let statuses: Vec<RunStatus> = s.state().runs.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [RunStatus::Done, RunStatus::Done, RunStatus::Done]
    );
    assert_eq!(s.state().runs[2].train_id, Some(TrainId(3)));
    assert_eq!(
        saying(&s.log_texts(), "entered railway"),
        [
            "06:03:00: 1A01 entered railway at (0, 0)",
            "06:03:28: 1B01 entered railway at (0, 0)",
        ]
    );
}

#[test]
fn jump_clock_dispatches_overdue_runs_in_run_order() {
    let services = vec![
        service("1A01", vec![start("06:05", 0, 1), remain_here()]),
        // why: earlier due time than 1A01, but second in state.runs.
        service("1B01", vec![start("06:03", 2, 3), remain_here()]),
        service("1C01", vec![start("06:07", 4, 5), remain_here()]),
        service("1D01", vec![start("06:20", 6, 5), remain_here()]),
    ];
    let mut s = session_with(&two_stations(), timetable(services));
    assert_eq!(
        s.handle(SimCommand::JumpClock { minutes: 10.0 }),
        CommandResult::done()
    );
    s.handle(SimCommand::Run);
    s.advance(SIM_DT);

    let statuses: Vec<RunStatus> = s.state().runs.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [
            RunStatus::Running,
            RunStatus::Running,
            RunStatus::Running,
            RunStatus::Pending,
        ]
    );
    let headcodes: Vec<&str> = s
        .state()
        .trains
        .iter()
        .map(|train| train.headcode.as_str())
        .collect();
    assert_eq!(headcodes, ["1A01", "1B01", "1C01"]);
    assert_eq!(s.state().runs[0].train_id, Some(TrainId(1)));
    assert_eq!(s.state().runs[1].train_id, Some(TrainId(2)));
    assert_eq!(s.state().runs[2].train_id, Some(TrainId(3)));
    assert_eq!(s.state().runs[3].train_id, None);
}

#[test]
fn resumed_session_dispatches_remaining_runs_identically() {
    let map = two_stations();
    let first = repeated(
        service("1A01", vec![start("06:00", 0, 1), finish_exit("06:03", 6)]),
        10.0,
        1,
        1,
    );
    let services = vec![
        first,
        service("1B01", vec![start("06:02", 1, 2), remain_here()]),
        service("1C01", vec![start("06:03", 0, 1), finish_exit("06:08", 6)]),
        service("1D01", vec![start("06:08", 6, 5), finish_exit("06:12", 0)]),
    ];
    let tt = timetable(services);

    let mut whole = session_with(&map, tt.clone());
    whole.handle(SimCommand::Run);
    whole.advance(240.0);

    // At 06:04: 1A01 done, 1A02 pending (06:10), 1B01 running at (1, 2), 1C01 overdue & blocked, 1D01 pending (06:08).
    let statuses: Vec<RunStatus> = whole.state().runs.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [
            RunStatus::Done,
            RunStatus::Pending,
            RunStatus::Running,
            RunStatus::Pending,
            RunStatus::Pending,
        ]
    );
    assert!(whole.state().runs[3].blocked_reported);

    let mut resumed = Session::new(EngineOptions {
        snapshot: Some(saved(&whole)),
        ..EngineOptions::new(&map, tt)
    });
    resumed.handle(SimCommand::Run);

    let blocker = TrainId(2);
    whole.advance(60.0);
    resumed.advance(60.0);
    assert!(
        whole
            .handle(SimCommand::TakeControl { train_id: blocker })
            .ok
    );
    assert!(
        whole
            .handle(SimCommand::RemoveTrain { train_id: blocker })
            .ok
    );
    assert!(
        resumed
            .handle(SimCommand::TakeControl { train_id: blocker })
            .ok
    );
    assert!(
        resumed
            .handle(SimCommand::RemoveTrain { train_id: blocker })
            .ok
    );
    whole.advance(600.0);
    resumed.advance(600.0);

    assert_eq!(resumed.state().runs, whole.state().runs);
    assert_eq!(resumed.state().trains, whole.state().trains);
    assert_eq!(resumed.log_texts(), whole.log_texts());
}

#[test]
fn run_due_returns_infinity_for_missing_or_non_starting_services() {
    let tt = timetable(vec![
        repeated(
            service("1A01", vec![start("06:05", 0, 1), remain_here()]),
            10.0,
            1,
            1,
        ),
        takeover(
            "2B01",
            vec![start_new_service("06:10", "1A01"), remain_here()],
        ),
    ]);
    let services = index_services(&tt);
    let make_run = |service: &str, repeat: i64| ServiceRun {
        service: service.to_owned(),
        repeat,
        status: RunStatus::Pending,
        blocked_reported: false,
        train_id: None,
    };
    let runs = [
        make_run("1A01", 0),
        make_run("1A01", 1),
        make_run("2B01", 0),
        make_run("MISSING", 0),
    ];
    assert_eq!(
        run_due(&runs, &services),
        [t("06:05"), t("06:15"), f64::INFINITY, f64::INFINITY]
    );
}
