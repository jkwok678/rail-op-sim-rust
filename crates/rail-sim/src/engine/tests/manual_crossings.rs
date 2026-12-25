use rail_core::map::RailMap;
use rail_core::track::TrackKind;

use super::signaller::*;
use crate::engine::{Engine, EngineOptions};
use crate::fixtures::{
    Session, cell, level_crossing, line, one_way_line, place, place_with, prefer, session,
    timetable,
};
use crate::graph::node_at;
use crate::route_lock::LOCKED_MESSAGE;
use crate::snapshot::parse_engine_snapshot;
use crate::types::BarrierState::{self, Down, Lowering, Raising, Up};
use crate::types::RouteKind::Preferred;
use crate::types::{CommandResult, LogLevel, LogLine, SimCommand};
use crate::view_types::LevelCrossingView;

/// X(0) >(1) -(2) L(3) -(4) X(5): one signal protecting one crossing.
fn guarded() -> RailMap {
    line("X>-L-X")
}

fn click(s: &mut Session) -> CommandResult {
    click_at(s, 3)
}

fn click_at(s: &mut Session, gx: i32) -> CommandResult {
    s.handle(SimCommand::ToggleCrossing { at: cell(gx, 0) })
}

fn only(crossings: Vec<LevelCrossingView>) -> LevelCrossingView {
    let [crossing] = <[_; 1]>::try_from(crossings).unwrap();
    crossing
}

fn crossing(s: &Session) -> LevelCrossingView {
    only(s.view().level_crossings)
}

/// The barriers of the only crossing, and whether it is marked as lowered by hand.
fn shown(s: &Session) -> (BarrierState, bool) {
    let crossing = crossing(s);
    (crossing.barriers, crossing.manual)
}

fn route_over(s: &mut Session) -> CommandResult {
    try_route(s, cell(1, 0), cell(5, 0), Preferred)
}

fn reminders(s: &mut Session) -> Vec<LogLine> {
    let mut lines = s.drain_log();
    lines.retain(|line| line.text.contains("lowered by hand"));
    lines
}

/// A running session with the crossing already down by hand.
fn down_by_hand() -> Session {
    let mut s = running(&guarded());
    assert_eq!(click(&mut s), done());
    s.advance(31.0);
    assert_eq!(shown(&s), (Down, true));
    s
}

/// Two tracks, one above the other, with one crossing over both.
fn two_tracks() -> Session {
    let mut map = RailMap::new();
    for gy in [0, 1] {
        place(&mut map, 0, gy, TrackKind::Exit, "EXITLEFT");
        place(&mut map, 1, gy, TrackKind::Signal, "SIGNALRIGHT");
        place(&mut map, 2, gy, TrackKind::Straight, "STRAIGHTH");
        let over = level_crossing();
        place_with(&mut map, 3, gy, TrackKind::Straight, "STRAIGHTH", over);
        place(&mut map, 4, gy, TrackKind::Straight, "STRAIGHTH");
        place(&mut map, 5, gy, TrackKind::Exit, "EXITRIGHT");
        for gx in 0..=5 {
            prefer(&mut map, (gx, gy), 3, 5);
        }
    }
    session(&map)
}

#[test]
fn a_click_lowers_and_raises_at_once_before_the_clock_starts() {
    let mut s = session(&guarded());
    for expected in [(Down, true), (Up, false)] {
        assert_eq!(click(&mut s), done());
        assert_eq!(shown(&s), expected);
    }
}

#[test]
fn a_click_takes_30_seconds_to_lower_once_the_clock_runs_and_is_refused_meanwhile() {
    let mut s = running(&guarded());
    click(&mut s);
    s.advance(20.0);
    assert_eq!(shown(&s).0, Lowering);
    assert_eq!(
        click(&mut s),
        refused("That level crossing is still moving.")
    );
    s.advance(11.0);
    assert_eq!(shown(&s).0, Down);
}

#[test]
fn a_click_takes_the_same_real_time_at_a_slow_clock_speed() {
    let mut s = running(&guarded());
    s.handle(SimCommand::SetSpeed { speed: 0.5 });
    click(&mut s);
    s.advance(16.0);
    assert_eq!(shown(&s).0, Down);
}

#[test]
fn never_rises_by_itself() {
    let mut s = down_by_hand();
    s.advance(1200.0);
    assert_eq!(shown(&s).0, Down);
    assert_eq!(s.state().counters.excess_lc_down_mins, 0.0);
}

#[test]
fn stays_down_after_a_train_has_passed_over_it() {
    let mut s = session(&guarded());
    s.add_train(cell(0, 0), cell(1, 0));
    run(&mut s);
    click(&mut s);
    s.advance(31.0);
    assert_eq!(route_over(&mut s), done());
    s.advance(200.0);
    assert!(s.state().trains.is_empty());
    assert_eq!(s.state().counters.crashed_trains, 0.0);
    s.advance(600.0);
    assert_eq!(shown(&s).0, Down);
}

#[test]
fn stays_down_when_a_route_over_it_is_cancelled() {
    let mut s = down_by_hand();
    route_over(&mut s);
    s.advance(2.0);
    assert_eq!(cancel(&mut s, cell(1, 0)), done());
    s.advance(600.0);
    assert_eq!(shown(&s).0, Down);

    let mut s = session(&guarded());
    click(&mut s);
    route_over(&mut s);
    cancel(&mut s, cell(1, 0));
    assert!(s.state().routes.is_empty());
    assert_eq!(shown(&s).0, Down);
}

#[test]
fn lets_a_route_clear_its_signal_at_once_with_no_lowering() {
    let mut s = down_by_hand();
    assert_eq!(route_over(&mut s), done());
    s.advance(1.0);
    assert_eq!(shown(&s).0, Down);
    assert_eq!(aspect(&s, 1), 3);
}

#[test]
fn is_raised_by_a_click_in_10_seconds_and_then_belongs_to_the_routes_again() {
    let mut s = down_by_hand();
    assert_eq!(click(&mut s), done());
    s.advance(5.0);
    assert_eq!(shown(&s).0, Raising);
    assert!(!click(&mut s).ok);
    s.advance(6.0);
    assert_eq!(shown(&s), (Up, false));
    route_over(&mut s);
    s.advance(2.0);
    assert_eq!(shown(&s).0, Lowering);
}

#[test]
fn cannot_be_raised_while_a_route_is_set_or_setting_over_it() {
    let mut s = down_by_hand();
    route_over(&mut s);
    assert!(s.state().pending.is_some());
    assert!(!click(&mut s).ok);
    s.advance(2.0);
    assert_eq!(
        click(&mut s),
        refused("A route is set over that level crossing.")
    );
    assert_eq!(shown(&s).0, Down);
}

#[test]
fn cannot_be_raised_while_a_train_is_on_it() {
    let mut s = session(&guarded());
    click(&mut s);
    s.add_train(cell(2, 0), cell(3, 0));
    assert_eq!(click(&mut s), refused("A train is on that level crossing."));
    assert_eq!(shown(&s).0, Down);
}

#[test]
fn every_cell_of_a_crossing_over_several_tracks_counts() {
    let mut s = two_tracks();
    click(&mut s);
    s.add_train(cell(2, 1), cell(3, 1));
    assert!(!click(&mut s).ok);

    let mut s = two_tracks();
    click(&mut s);
    let other = try_route(&mut s, cell(1, 1), cell(5, 1), Preferred);
    assert_eq!(other, done());
    assert!(!click(&mut s).ok);
    assert_eq!(shown(&s).0, Down);
}

#[test]
fn refuses_a_route_over_it_while_it_lowers_or_raises() {
    let moving = refused(
        "A level crossing on that route is still moving. Try again when its barriers stop.",
    );
    let mut s = running(&guarded());
    click(&mut s);
    s.advance(5.0);
    assert_eq!(route_over(&mut s), moving);
    s.advance(30.0);
    click(&mut s);
    s.advance(2.0);
    assert_eq!(route_over(&mut s), moving);
    assert!(s.state().routes.is_empty());
}

/// Checks the excess minutes counted for a spell down since `since`, less an allowance.
fn assert_excess(s: &Session, since: f64, allowed: f64, more_than: f64) {
    let expected = (s.state().time - since - allowed) / 60.0;
    assert!(expected > more_than);
    let counted = s.state().counters.excess_lc_down_mins;
    assert!((counted - expected).abs() < 5e-6, "{counted} {expected}");
}

#[test]
fn counts_excess_down_time_in_full_when_no_train_has_used_it() {
    let mut s = down_by_hand();
    let since = s.state().crossings[0].down_since;
    s.advance(300.0);
    click(&mut s);
    assert_excess(&s, since, 0.0, 5.0);
}

#[test]
fn allows_3_minutes_down_once_a_train_has_crossed() {
    let mut s = session(&guarded());
    s.add_train(cell(0, 0), cell(1, 0));
    run(&mut s);
    click(&mut s);
    s.advance(31.0);
    let since = s.state().crossings[0].down_since;
    route_over(&mut s);
    s.advance(400.0);
    assert!(s.state().trains.is_empty());
    click(&mut s);
    assert_excess(&s, since, 180.0, 0.0);
}

/// The crossing at 14 down by hand under a lock, with the train that caused the lock gone.
fn locked_over() -> Session {
    let mut s = session(&one_way_line("X------->-----L-----X"));
    click_at(&mut s, 14);
    set(&mut s, 8, 20, Preferred);
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run(&mut s);
    for _ in 0..1200 {
        if s.needs_lock(&s.state().routes[0]) {
            break;
        }
        s.advance(0.1);
    }
    assert!(lock(&mut s, cell(8, 0)).ok);
    assert_eq!(s.state().locked_routes.len(), 1);
    take_away(&mut s, train);
    s
}

#[test]
fn cannot_be_raised_until_a_lock_over_it_ends() {
    let mut s = locked_over();
    s.advance(100.0);
    assert_eq!(click_at(&mut s, 14), refused(LOCKED_MESSAGE));
    assert_eq!(shown(&s).0, Down);
    s.advance(21.0);
    assert!(s.state().locked_routes.is_empty());
    assert_eq!(click_at(&mut s, 14), done());
    assert_eq!(shown(&s).0, Raising);
}

#[test]
fn stays_down_when_a_lock_over_it_ends_and_only_then_warns() {
    let mut s = locked_over();
    s.drain_log();
    s.advance(100.0);
    assert!(reminders(&mut s).is_empty());
    s.advance(300.0);
    assert!(s.state().locked_routes.is_empty());
    assert_eq!(shown(&s), (Down, true));
    assert_eq!(reminders(&mut s).len(), 1);
}

#[test]
fn a_crossing_lowered_for_a_route_cannot_be_taken_over_and_rises_by_itself() {
    let mut s = session(&guarded());
    route_over(&mut s);
    assert_eq!(shown(&s), (Down, false));
    assert_eq!(
        click(&mut s),
        refused("That level crossing was lowered for a route. It rises by itself.")
    );
    cancel(&mut s, cell(1, 0));
    assert_eq!(shown(&s).0, Up);

    let mut s = running(&guarded());
    route_over(&mut s);
    s.advance(5.0);
    assert!(!click(&mut s).ok);
    assert_eq!(shown(&s), (Lowering, false));
}

/// why: a train facing against the route cancels it as it starts, and is still
/// on the crossing. The checks refuse that state, so this goes past them.
#[test]
fn barriers_stay_down_while_a_train_is_on_the_crossing_though_its_route_is_gone() {
    let mut s = session(&guarded());
    route_over(&mut s);
    let train = s.add_train(cell(4, 0), cell(3, 0));
    Engine::handle(&mut s, SimCommand::Run);
    let over = node_at(s.graph(), cell(3, 0)).unwrap();
    let mut seen = 0;
    for _ in 0..100 {
        Engine::advance(&mut s, 0.1);
        let on = s.state().trains.find(train);
        if on.is_some_and(|train| train.segs.iter().any(|seg| seg.node == over)) {
            seen += 1;
            assert!(s.state().routes.is_empty());
            assert_eq!(shown(&s).0, Down);
        }
    }
    assert!(seen > 20, "{seen}");
}

#[test]
fn warns_once_each_time_it_comes_down() {
    let mut s = down_by_hand();
    s.advance(300.0);
    let lines = reminders(&mut s);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].level, LogLevel::Warning);
    assert!(lines[0].text.contains("Click it to raise it"));
    click(&mut s);
    s.advance(11.0);
    click(&mut s);
    s.advance(31.0);
    assert_eq!(reminders(&mut s).len(), 1);
}

#[test]
fn does_not_warn_while_a_route_is_over_it_and_does_again_when_the_route_goes() {
    let mut s = down_by_hand();
    let seen = |s: &mut Session| (reminders(s).len(), crossing(s).forgotten);
    assert_eq!(seen(&mut s), (1, true));
    route_over(&mut s);
    s.advance(5.0);
    assert_eq!(seen(&mut s), (0, false));
    cancel(&mut s, cell(1, 0));
    s.advance(5.0);
    assert_eq!(seen(&mut s), (1, true));
}

#[test]
fn shows_as_forgotten_only_while_its_barriers_are_down() {
    let mut s = running(&guarded());
    for (seconds, down) in [(31.0, true), (11.0, false)] {
        click(&mut s);
        assert!(!crossing(&s).forgotten);
        s.advance(seconds);
        assert_eq!(crossing(&s).forgotten, down);
    }
}

#[test]
fn does_not_warn_for_a_crossing_a_route_lowered() {
    let mut s = session(&guarded());
    route_over(&mut s);
    s.advance(100.0);
    assert!(reminders(&mut s).is_empty());
}

#[test]
fn sends_the_client_each_change_once() {
    let mut s = session(&guarded());
    assert_eq!(s.drain_changes().level_crossings, None);
    for (barriers, manual) in [(Down, true), (Up, false)] {
        click(&mut s);
        let sent = only(s.drain_changes().level_crossings.unwrap());
        assert_eq!((sent.barriers, sent.manual), (barriers, manual));
        assert_eq!(s.drain_changes().level_crossings, None);
    }

    let mut s = down_by_hand();
    s.drain_changes();
    route_over(&mut s);
    s.advance(1.0);
    let sent = only(s.drain_changes().level_crossings.unwrap());
    assert_eq!((sent.barriers, sent.forgotten), (Down, false));
}

/// The same session saved, read back and run on.
fn resumed(s: &Session) -> Session {
    let saved = serde_json::to_value(s.snapshot()).unwrap();
    let mut resumed = Session::new(EngineOptions {
        snapshot: Some(parse_engine_snapshot(saved).unwrap()),
        ..EngineOptions::new(&guarded(), timetable(Vec::new()))
    });
    run(&mut resumed);
    resumed
}

#[test]
fn resumes_a_session_saved_while_one_is_down_by_hand() {
    let mut s = resumed(&down_by_hand());
    assert_eq!(shown(&s), (Down, true));
    s.advance(900.0);
    assert_eq!(shown(&s).0, Down);
    // The only warning is the one in the saved log.
    assert_eq!(reminders(&mut s).len(), 1);
    assert_eq!(click(&mut s), done());
    s.advance(11.0);
    assert_eq!(shown(&s).0, Up);
}

#[test]
fn resumes_a_session_saved_while_one_is_being_lowered_by_hand() {
    let mut s = running(&guarded());
    click(&mut s);
    s.advance(10.0);
    let mut s = resumed(&s);
    for (seconds, state) in [(0.0, Lowering), (25.0, Down), (600.0, Down)] {
        s.advance(seconds);
        assert_eq!(shown(&s).0, state);
    }
}
