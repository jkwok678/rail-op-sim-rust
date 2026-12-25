use super::signaller::*;
use crate::fixtures::{CELL, Session, cell, line, passing_loop, session};
use crate::types::BarrierState::{Down, Lowering, Raising, Up};
use crate::types::RouteKind::{Preferred, Unrestricted};
use crate::types::{SimCommand, TrainStatus};

/// X(0) >(1) -(2) L(3) -(4) X(5): one signal protecting one crossing.
const GUARDED: &str = "X>-L-X";

/// The guarded crossing with the clock running and a route being set over it.
fn lowering() -> Session {
    let mut s = running(&line(GUARDED));
    set(&mut s, 1, 5, Preferred);
    s
}

#[test]
fn barriers_stand_up_and_come_down_at_once_before_the_clock_starts() {
    let mut s = session(&line(GUARDED));
    assert_eq!(barriers(&s), [Up]);
    set(&mut s, 1, 5, Preferred);
    assert_eq!(barriers(&s), [Down]);
    assert_eq!(aspect(&s, 1), 3);
}

#[test]
fn the_signal_is_held_at_red_for_the_30_seconds_the_barriers_take_to_lower() {
    let mut s = lowering();
    for (seconds, state, shown) in [(1.0, Lowering, 0), (28.0, Lowering, 0), (2.0, Down, 3)] {
        s.advance(seconds);
        assert_eq!((barriers(&s), aspect(&s, 1)), (vec![state], shown));
    }
}

#[test]
fn barriers_lower_in_the_same_real_time_at_slow_clock_speeds() {
    let mut s = running(&line(GUARDED));
    s.handle(SimCommand::SetSpeed { speed: 0.5 });
    set(&mut s, 1, 5, Preferred);
    s.advance(16.0);
    assert_eq!(barriers(&s), [Down]);
}

#[test]
fn barriers_rise_once_the_route_is_gone_and_let_no_other_be_set_meanwhile() {
    let mut s = lowering();
    s.advance(91.0);
    assert_eq!(cancel(&mut s, cell(1, 0)), done());
    s.advance(1.0);
    assert_eq!(barriers(&s), [Raising]);
    let mins = s.state().counters.excess_lc_down_mins;
    assert!((mins - 61.0 / 60.0).abs() < 0.05, "{mins}");
    assert_eq!(
        try_route(&mut s, cell(1, 0), cell(5, 0), Preferred),
        refused(
            "A level crossing on that route is still moving. Try again when its barriers stop."
        )
    );
    s.advance(10.0);
    assert_eq!(barriers(&s), [Up]);
    set(&mut s, 1, 5, Preferred);
}

#[test]
fn moving_barriers_send_a_route_another_way_round() {
    let mut map = passing_loop();
    map.add_level_crossing(3 * CELL, 0);
    let mut s = running(&map);
    s.handle(SimCommand::ToggleCrossing { at: cell(3, 0) });
    assert_eq!(barriers(&s), [Lowering]);
    set(&mut s, 0, 7, Preferred);
    let through = s.view().pending_route.unwrap().segs;
    assert!(through.iter().any(|seg| (seg.gx, seg.gy) == (3, 1)));
}

#[test]
fn no_automatic_route_is_set_over_a_crossing_and_none_starts_or_ends_on_one() {
    let mut s = session(&line(GUARDED));
    assert!(!s.handle(SimCommand::SetAllAutoRoutes).ok);
    for (from, to, message) in [
        (3, 5, "A route cannot start on a level crossing."),
        (2, 3, "A route cannot end on a level crossing."),
    ] {
        let result = try_route(&mut s, cell(from, 0), cell(to, 0), Unrestricted);
        assert_eq!(result, refused(message));
    }
    assert!(s.state().routes.is_empty());
}

#[test]
fn a_train_goes_over_and_the_barriers_rise_behind_it_with_3_minutes_allowed_down() {
    let mut s = session(&line(GUARDED));
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run(&mut s);
    set(&mut s, 1, 5, Preferred);
    s.advance(20.0);
    // Held at the signal, which stands at the near edge of cell 1.
    assert_eq!(s.train(train).speed, 0.0);
    assert_eq!(s.front_cell(train), cell(0, 0));
    s.advance(120.0);
    assert!(s.state().trains.is_empty());
    assert_ne!(barriers(&s), [Down]);
    assert_eq!(s.state().counters.excess_lc_down_mins, 0.0);
    assert_eq!(s.state().counters.crashed_trains, 0.0);
}

#[test]
fn a_train_that_runs_onto_a_crossing_with_the_barriers_up_is_wrecked() {
    let mut s = session(&line("X-L-X"));
    let train = s.add_train(cell(0, 0), cell(1, 0));
    run(&mut s);
    s.advance(120.0);
    assert_eq!(s.train(train).status, TrainStatus::Crashed);
    assert_eq!(s.front_cell(train), cell(2, 0));
    assert_eq!(s.state().counters.crashed_trains, 1.0);
    let crashed = "CRASHED INTO ROAD TRAFFIC AT A LEVEL CROSSING";
    assert!(texts(&mut s).iter().any(|text| text.contains(crashed)));
}
