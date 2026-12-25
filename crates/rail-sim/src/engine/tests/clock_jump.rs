use rail_core::timetable::Timetable;

use crate::clock::SIM_DT;
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{
    Session, cell, line, name_cells, one_way_line, service, session, session_with, timetable,
};
use crate::types::{
    BarrierState, CommandResult, LockedRoute, LogLevel, LogLine, Route, RouteKind, SimCommand,
    TrainStatus,
};

fn jump(s: &mut Session, minutes: f64) -> CommandResult {
    s.handle(SimCommand::JumpClock { minutes })
}

/// Stops the clock, moves it and starts it again.
fn jump_paused(s: &mut Session, minutes: f64) {
    for command in [
        SimCommand::Pause,
        SimCommand::JumpClock { minutes },
        SimCommand::Run,
    ] {
        assert_eq!(s.handle(command), CommandResult::done());
    }
}

/// A running session with a route set.
fn routed(mut s: Session, from: i32, to: i32) -> Session {
    s.handle(SimCommand::Run);
    s.handle(route_to(from, to));
    s
}

fn skipped_service() -> Timetable {
    timetable(vec![service(
        "1A01",
        vec![start("06:05", 0, 1), finish_exit("06:09", 3)],
    )])
}

#[test]
fn moves_only_the_time_and_keeps_the_carry() {
    let mut s = session(&line("X--X"));
    let start = s.state().time;
    for minutes in [1.0, 10.0, 60.0] {
        assert_eq!(jump(&mut s, minutes), CommandResult::done());
    }
    assert_eq!(s.state().time, start + 71.0 * 60.0);
    s.handle(SimCommand::Run);
    s.advance(0.25);
    let carry = s.state().carry;
    s.handle(SimCommand::Pause);
    jump(&mut s, 1.0);
    assert_eq!(s.state().carry, carry);
}

#[test]
fn is_refused_while_running_and_unless_whole_minutes_forward() {
    let mut s = session(&line("X--X"));
    s.handle(SimCommand::Run);
    let at = s.state().time;
    assert!(!jump(&mut s, 1.0).ok);
    s.handle(SimCommand::Pause);
    for minutes in [1.5, 0.0, -1.0] {
        assert!(!jump(&mut s, minutes).ok, "{minutes}");
    }
    assert_eq!(s.state().time, at);
}

#[test]
fn lets_a_crossing_that_was_lowering_finish_on_the_next_step() {
    let mut s = routed(session(&line("X>-L-X")), 1, 5);
    let barriers = |s: &Session| s.view().level_crossings[0].barriers;
    s.advance(1.0);
    assert_eq!(barriers(&s), BarrierState::Lowering);
    jump_paused(&mut s, 1.0);
    s.advance(SIM_DT);
    assert_eq!(barriers(&s), BarrierState::Down);
}

#[test]
fn counts_the_jump_as_time_down_when_the_barriers_then_rise() {
    let mut s = routed(session(&line("X>-L-X")), 1, 5);
    s.advance(31.0);
    jump_paused(&mut s, 10.0);
    s.handle(SimCommand::CancelRoute {
        at: cell(1, 0),
        lock: false,
    });
    s.advance(SIM_DT * 2.0);
    assert!(s.state().counters.excess_lc_down_mins > 10.0);
}

#[test]
fn commits_a_pending_route_on_the_next_step() {
    let mut s = routed(session(&one_way_line("X>----->-X")), 1, 7);
    assert!(s.state().pending.is_some());
    jump_paused(&mut s, 1.0);
    s.advance(SIM_DT);
    assert_eq!(s.state().pending, None);
    assert_eq!(s.state().routes.len(), 1);
}

#[test]
fn brings_a_service_on_late_when_its_time_was_skipped() {
    let mut s = session_with(&line("X--X"), skipped_service());
    jump(&mut s, 10.0);
    s.handle(SimCommand::Run);
    s.advance(SIM_DT);
    assert_eq!(s.state().trains.len(), 1);
    let log = s.drain_log();
    assert!(log.iter().any(|l| l.text.contains("entered railway")));
}

#[test]
fn lets_a_dwelling_train_leave_on_the_next_step() {
    let mut map = line("X-P-P-X");
    name_cells(&mut map, &[2], 0, "Ashfield");
    let actions = vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:01", "06:30"),
        finish_exit("06:40", 6),
    ];
    let s = session_with(&map, timetable(vec![service("1A01", actions)]));
    let mut s = routed(s, 0, 6);
    let standing = |s: &Session| {
        let mut trains = s.state().trains.iter();
        trains.any(|train| train.status == TrainStatus::Dwelling)
    };
    for _ in 0..1500 {
        s.advance(SIM_DT);
        if standing(&s) {
            break;
        }
    }
    assert!(standing(&s));
    jump_paused(&mut s, 60.0);
    s.advance(SIM_DT * 2.0);
    let train = s.state().trains.iter().next().unwrap();
    assert_eq!(train.working.at, None);
    assert_ne!(train.status, TrainStatus::Dwelling);
}

#[test]
fn releases_a_locked_route_that_came_due() {
    let mut s = session(&one_way_line("X>----->-----X"));
    let release_at = s.state().time + 30.0;
    s.state_mut().locked_routes.push(LockedRoute {
        route: Route {
            id: "R9".to_owned(),
            kind: RouteKind::Preferred,
            segs: Vec::new(),
        },
        release_at,
        part_of: None,
    });
    jump(&mut s, 1.0);
    assert_eq!(s.state().locked_routes, []);
}

#[test]
fn logs_the_jump_at_the_time_before_it() {
    let mut s = session(&line("X--X"));
    for (minutes, expected) in [
        (10.0, "06:00:00: Timetable clock incremented by 10m"),
        (60.0, "06:10:00: Timetable clock incremented by 1h"),
        (125.0, "07:10:00: Timetable clock incremented by 2h 5m"),
    ] {
        let time = s.state().time;
        assert_eq!(jump(&mut s, minutes), CommandResult::done());
        let line = LogLine {
            time,
            level: LogLevel::Info,
            text: expected.to_owned(),
            screen: None,
        };
        assert_eq!(s.drain_log(), [line]);
    }
}

#[test]
fn plays_the_same_twice_from_the_same_commands() {
    let play = || {
        let mut s = session_with(&line("X--X"), skipped_service());
        jump(&mut s, 10.0);
        s.handle(SimCommand::Run);
        s.advance(30.0);
        s.snapshot()
    };
    assert_eq!(play(), play());
}

#[test]
fn routes_at_slow_clock_speeds_set_in_the_same_real_time() {
    let mut s = session(&one_way_line("X>----->-X"));
    s.handle(SimCommand::Run);
    s.handle(SimCommand::SetSpeed { speed: 0.125 });
    s.handle(route_to(1, 7));
    s.advance(0.5);
    assert_eq!(s.state().routes.len(), 1);
}
