use indexmap::IndexSet;
use rail_core::map::RailMap;
use rail_core::timetable::TrainSpec;
use rail_core::track::TrackKind;

use crate::chances::{Chances, RAILOS_CHANCES};
use crate::clock::SIM_DT;
use crate::disruptions::DisruptionLevel;
use crate::engine::EngineOptions;
use crate::fixtures::play::*;
use crate::fixtures::{
    Session, TRAIN, cell, crossing_lines, line, linked_line, name_cells, passing_loop, place, t,
    timetable,
};
use crate::graph::build_graph;
use crate::speed_restrictions::plain_track_of;
use crate::types::{CommandResult, LogLevel, SimCommand, TrainId};

const HOUR: f64 = 3600.0;
/// why: the fewest days give the commonest restriction allowed, one minute in two.
const OFTEN: f64 = 0.0;

fn chances(days: f64) -> Chances {
    Chances {
        track_days: always(days),
        ..RAILOS_CHANCES
    }
}

fn restricting(map: &RailMap, days: f64) -> Session {
    failing_session(map, timetable(Vec::new()), chances(days), 0)
}

fn running(map: &RailMap, days: f64) -> Session {
    let mut s = restricting(map, days);
    s.handle(SimCommand::Run);
    s
}

/// The times of the steps that made a check.
///
/// why: the generator moves only when something is rolled, so that shows a check.
fn checks_within(s: &mut Session, seconds: f64) -> Vec<f64> {
    let mut at = Vec::new();
    let end = s.state().time + seconds;
    while s.state().time < end {
        let before = s.state().random;
        s.advance(SIM_DT);
        if s.state().random != before {
            at.push(s.state().time);
        }
        close_all(s);
    }
    at
}

#[test]
fn plain_track_is_straight_directed_and_curved_and_nothing_else() {
    let kinds_in = |map: &RailMap| -> IndexSet<TrackKind> {
        let graph = build_graph(map);
        let plain = plain_track_of(&graph);
        plain.into_iter().map(|id| graph[id].kind).collect()
    };
    let mut map = RailMap::new();
    place(&mut map, 0, 5, TrackKind::Directed, "DIRECTEDLEFT");
    place(&mut map, 2, 5, TrackKind::BridgeUnderpass, "UNDERPASS1");
    assert_eq!(kinds_in(&map), IndexSet::from([TrackKind::Directed]));
    assert_eq!(
        kinds_in(&passing_loop()),
        IndexSet::from([TrackKind::Straight, TrackKind::Curved])
    );
    for other in [
        linked_line(true),
        crossing_lines(false),
        crossing_lines(true),
        line("[>-X"),
    ] {
        assert_eq!(kinds_in(&other), IndexSet::from([TrackKind::Straight]));
    }
}

#[test]
fn plain_track_still_counts_with_a_platform_a_level_crossing_or_a_name() {
    let mut map = line("X-PL>X");
    name_cells(&mut map, &[1], 0, "Ashfield");
    let graph = build_graph(&map);
    let plain = plain_track_of(&graph).into_iter();
    let cells: Vec<_> = plain.map(|id| graph[id].cell).collect();
    assert_eq!(cells, [cell(1, 0), cell(2, 0), cell(3, 0)]);
}

#[test]
fn the_check_comes_on_the_minute_and_does_not_drift() {
    let mut s = running(&line("X-->--X"), NEVER);
    let at = checks_within(&mut s, 2.0 * HOUR + 1.0);
    assert_eq!(at.len(), 120);
    let mut minute = t("06:00");
    for time in at {
        minute += 60.0;
        assert!((time - minute).abs() < SIM_DT * 1.01, "{time}");
    }
}

#[test]
fn the_check_comes_at_the_same_time_in_a_session_saved_part_way_through_a_minute() {
    let map = line("X-->--X");
    let mut s = running(&map, NEVER);
    s.advance(90.0);
    let mut resumed = Session::new(EngineOptions {
        chances: chances(NEVER),
        snapshot: Some(saved(&s)),
        ..EngineOptions::new(&map, timetable(Vec::new()))
    });
    resumed.handle(SimCommand::Run);
    let at = checks_within(&mut resumed, 60.0);
    assert_eq!(at, checks_within(&mut s, 60.0));
    assert_eq!(at.len(), 1);
}

#[test]
fn the_check_comes_once_after_a_jump_of_the_clock() {
    let mut s = running(&line("X-->--X"), NEVER);
    s.advance(10.0);
    s.handle(SimCommand::Pause);
    assert!(s.handle(SimCommand::JumpClock { minutes: 60.0 }).ok);
    s.handle(SimCommand::Run);
    assert_eq!(checks_within(&mut s, 40.0).len(), 1);
}

#[test]
fn nothing_is_drawn_while_off_before_the_start_or_without_plain_track() {
    for (track, run, off) in [
        ("X-->--X", true, true),
        ("X-->--X", false, false),
        ("X>X", true, false),
    ] {
        let mut s = restricting(&line(track), OFTEN);
        if off {
            let mode = DisruptionLevel::None;
            s.handle(SimCommand::SetFailureMode { mode });
        }
        if run {
            s.handle(SimCommand::Run);
        }
        let before = s.state().random;
        s.advance(HOUR);
        let end = t(if run { "07:00" } else { "06:00" });
        assert!((s.state().time - end).abs() < 0.0005);
        assert_eq!(s.state().random, before);
        assert_eq!(s.state().failures, []);
    }
}

#[test]
fn the_chance_follows_the_days_and_the_track_up_to_one_minute_in_two() {
    for (days, expected) in [
        (OFTEN, 1.0 / 2.0),
        // Days × 1,440 ÷ pieces, rounded down.
        (3.9 * 4.0 / 1440.0, 1.0 / 3.0),
    ] {
        let mut s = running(&line("X-->--X"), days);
        let mut hits = 0.0;
        for minute in 0..2000 {
            let state = s.state_mut();
            state.failures.clear();
            // why: straight to the step that crosses into the next minute.
            state.time = t("06:00") + f64::from(minute) * 60.0 + 59.95;
            s.advance(SIM_DT);
            hits += s.state().failures.len() as f64;
            close_all(&mut s);
        }
        assert!((hits / 2000.0 - expected).abs() < 0.05, "{hits}");
    }
}

#[test]
fn a_check_does_nothing_when_the_piece_it_picks_is_already_restricted() {
    let mut s = restricting(&line("X>-X"), OFTEN);
    break_at(&mut s, cell(2, 0), 60.0);
    s.handle(SimCommand::Run);
    s.advance(1800.0);
    assert_eq!(s.state().failures.len(), 1);
    assert_eq!(s.state().messages, []);
}

#[test]
fn a_restriction_is_told_on_the_log_on_screen_and_in_a_message_and_lifted_later() {
    let mut map = line("X>PX");
    name_cells(&mut map, &[2], 0, "Ashfield");
    let mut s = running(&map, OFTEN);
    for _ in 0..100 {
        s.advance(60.0);
    }
    let failure = s.state().failures[0].clone();
    assert_eq!(failure.node, node_on(&s, cell(2, 0)));
    let line = last_line(&mut s);
    assert_eq!(line.level, LogLevel::Warning);
    let clock = &line.text[..8];
    assert!(clock.starts_with("06:") && clock.ends_with(":00"));
    let told = "Temporary Speed Restriction at Ashfield";
    assert_eq!(line.text, format!("{clock} WARNING: {told}"));
    assert_eq!(line.screen, Some(format!("{clock}: {told}")));
    assert_eq!(
        message_texts(&s),
        [
            "Temporary Speed Restriction imposed at Ashfield. Speed limit of 10km/hour applies until track repaired."
        ]
    );
    let minutes = (failure.repair_at - failure.failed_at) / 60.0;
    assert!((10.0..=179.0).contains(&minutes), "{minutes}");

    close_all(&mut s);
    let mode = DisruptionLevel::None;
    s.handle(SimCommand::SetFailureMode { mode });
    s.advance(3.0 * HOUR);
    assert_eq!(s.state().failures, []);
    let lifted = format!("{told} lifted, track restored to full working order");
    let line = last_line(&mut s);
    assert_eq!(line.level, LogLevel::Info);
    assert!(line.text.contains(&lifted));
    assert!(line.screen.unwrap().contains(&lifted));
    assert_eq!(message_texts(&s), [format!("{lifted}.")]);
}

#[test]
fn a_restriction_does_not_stop_a_route_being_set_over_it() {
    let mut s = restricting(&line("X>--X"), NEVER);
    break_at(&mut s, cell(2, 0), 60.0);
    assert_eq!(s.handle(route_to(1, 4)), CommandResult::done());
}

const LIMIT: f64 = 10.0 / 3.6;

/// A long line with a train at 30 m/s.
///
/// why: brakes weak enough to need several pieces of track to slow down in.
fn with_fast_train() -> (Session, TrainId) {
    let mut s = running(&line("X--------------------X"), NEVER);
    let spec = TrainSpec {
        brake_force_tonnes: 20.0,
        ..TRAIN
    };
    let id = s.add_train_as(cell(1, 0), cell(2, 0), &spec);
    s.train_mut(id).speed = 30.0;
    (s, id)
}

#[test]
fn a_fast_train_brakes_at_its_full_rate_for_one_ahead_or_under_it() {
    for gx in [3, 2] {
        let (mut s, id) = with_fast_train();
        s.advance(SIM_DT);
        break_at(&mut s, cell(gx, 0), 60.0);
        let node = node_on(&s, cell(gx, 0));
        let full_brake = s.train(id).brake_rate * SIM_DT;
        let before = s.train(id).speed;
        s.advance(SIM_DT);
        assert!((before - s.train(id).speed - full_brake).abs() < 0.005);
        while s.train(id).segs.iter().any(|seg| seg.node <= node) {
            let before = s.train(id).speed;
            s.advance(SIM_DT);
            let speed = s.train(id).speed;
            assert!(before - speed <= full_brake + 1e-9);
            assert!(speed >= LIMIT - 1e-9);
        }
        s.advance(20.0);
        assert!(s.train(id).speed > LIMIT * 2.0);
    }
}

#[test]
fn a_fast_train_keeps_to_10_km_h_over_one_it_had_room_to_brake_for() {
    let (mut s, id) = with_fast_train();
    break_at(&mut s, cell(15, 0), 60.0);
    let node = node_on(&s, cell(15, 0));
    let is_on = |s: &Session| s.train(id).segs.iter().any(|seg| seg.node == node);
    let mut over = Vec::new();
    while s.front_cell(id).gx <= 18 {
        let was_on = is_on(&s);
        s.advance(SIM_DT);
        // why: the step that reaches it is still braking for it.
        if was_on && is_on(&s) {
            over.push(s.train(id).speed);
        }
    }
    assert!(!over.is_empty());
    let allowed = LIMIT * 0.9..=LIMIT + 1e-6;
    assert!(over.iter().all(|speed| allowed.contains(speed)));
}
