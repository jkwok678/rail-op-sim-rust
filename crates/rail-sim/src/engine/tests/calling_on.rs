//! Trains called on past a red signal into an occupied platform.

use rail_core::map::RailMap;
use rail_core::track::TrackKind;

use crate::engine::EngineOptions;
use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;
use crate::types::SimCommand::*;
use crate::types::{BarrierState, RouteKind, Train, TrainStatus, WaitReason};
use crate::view_types::{SignalView, TrainView};

/// A signal in cell 2, points in cell 5 and a platform, Bay, ending at buffers.
/// A train sent up the diverging leg misses Bay:
///
/// ```text
///  row 1:                              (6,1)╱‾ X(7,1)
///  row 0:  X(0) -(1) >(2) -(3) -(4) SW(5) P(6) P(7) P(8) P(9) ](10)
/// ```
fn points_ahead() -> RailMap {
    let mut map = RailMap::new();
    place(&mut map, 0, 0, TrackKind::Exit, "EXITLEFT");
    place(&mut map, 1, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 2, 0, TrackKind::Signal, "SIGNALRIGHT");
    place(&mut map, 3, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 4, 0, TrackKind::Straight, "STRAIGHTH");
    place(&mut map, 5, 0, TrackKind::Switch, "SWITCH1");
    for gx in 6..=9 {
        place_with(
            &mut map,
            gx,
            0,
            TrackKind::Straight,
            "STRAIGHTH",
            platform(),
        );
    }
    place(&mut map, 10, 0, TrackKind::Buffer, "BUFFERRIGHT");
    place(&mut map, 6, 1, TrackKind::Curved, "CURVE1");
    place(&mut map, 7, 1, TrackKind::Exit, "EXITRIGHT");
    name_cells(&mut map, &[6, 7, 8, 9], 0, "Bay");
    direct(&mut map, (0, 0), (10, 0));
    direct(&mut map, (10, 0), (0, 0));
    prefer(&mut map, (5, 0), 3, 2);
    prefer(&mut map, (6, 1), 6, 5);
    prefer(&mut map, (7, 1), 3, 5);
    map
}

/// 1A01 stands in Bay with its front in a cell, and 2B02 at the red signal in cell 2.
fn waiting(map: &RailMap, front: i32) -> Session {
    let calls = |rear, front, time| {
        let actions = vec![
            start("06:00", rear, front),
            arrive("Bay", time),
            remain_here(),
        ];
        move |name: &str| service(name, actions)
    };
    let services = vec![
        calls(front - 1, front, "06:00")("1A01"),
        calls(0, 1, "06:05")("2B02"),
    ];
    let s = run_for(map, services, 60.0);
    let view = second_view(&s);
    assert_eq!(view.status, TrainStatus::Waiting);
    assert_eq!(view.wait, Some(WaitReason::Signal));
    assert!(view.calling_on_allowed);
    s
}

fn second(s: &Session) -> &Train {
    s.train(s.headed("2B02"))
}

fn second_view(s: &Session) -> TrainView {
    let mut trains = s.view().trains.into_iter();
    trains.find(|train| train.headcode == "2B02").unwrap()
}

fn signal(s: &Session) -> SignalView {
    let mut signals = s.view().signals.into_iter();
    signals.find(|signal| signal.gx == 2).unwrap()
}

fn call_on(s: &mut Session) {
    s.order(CallOn { at: cell(2, 0) });
}

fn cancel(s: &mut Session, gx: i32) {
    s.order(CancelRoute {
        at: cell(gx, 0),
        lock: false,
    });
}

fn assert_arrives_at_bay(s: &mut Session) {
    s.advance(180.0);
    let log = s.log_texts().join("\n");
    assert!(log.contains("2B02 arrived at Bay"), "{log}");
    assert!(!log.contains("2B02 missed its stop"), "{log}");
}

#[test]
fn a_called_on_train_runs_past_the_red_signal_at_30_kmh() {
    let map = named_line("-->-PPPP]", &[(&[4, 5, 6, 7], "Bay")]);
    let mut s = waiting(&map, 7);
    s.drain_changes();
    call_on(&mut s);
    // why: the aspect stays at red, so the calling-on light alone must send the signals.
    assert_eq!(s.drain_changes().signals, Some(s.view().signals));
    assert_eq!((signal(&s).calling_on, signal(&s).aspect), (true, 0));
    let mut routes = s.view().routes.into_iter();
    assert!(routes.any(|route| route.kind == RouteKind::Unrestricted));

    let mut peak: f64 = 0.0;
    for _ in 0..40 {
        s.advance(1.0);
        peak = peak.max(second_view(&s).speed_kmh);
    }
    assert!(peak > 0.0 && peak <= 30.05, "{peak}");
    assert_eq!(s.state().counters.spads, 0.0);

    s.advance(120.0);
    assert_eq!(s.state().counters.crashed_trains, 0.0);
    assert!(s.log_texts().join("\n").contains("2B02 arrived at Bay"));
    assert!(!signal(&s).calling_on);
}

#[test]
fn a_train_about_to_leave_towards_the_signal_does_not_allow_it() {
    let map = named_line("-->-PPPP]", &[(&[4, 5, 6, 7], "Bay")]);
    let leaving = vec![
        start("06:00", 7, 6),
        stop("Bay", "06:00", "06:10"),
        remain_here(),
    ];
    let coming = vec![start("06:00", 0, 1), arrive("Bay", "06:05"), remain_here()];
    let services = vec![service("1A01", leaving), service("2B02", coming)];
    let view = second_view(&run_for(&map, services, 60.0));
    assert_eq!(view.wait, Some(WaitReason::Signal));
    assert!(!view.calling_on_allowed);
}

/// An unrestricted route already covers part of the way to Bay.
fn waiting_with_a_route() -> Session {
    let mut s = waiting(&points_ahead(), 9);
    s.set_route(3, 4, RouteKind::Unrestricted);
    s.advance(10.0);
    s
}

#[test]
fn the_free_track_ahead_is_locked_even_where_a_route_covers_part_of_it() {
    let mut s = waiting_with_a_route();
    call_on(&mut s);
    let locked = "Those points are locked by a route.";
    s.refused(TogglePoints { at: cell(5, 0) }, locked);
    assert_arrives_at_bay(&mut s);
}

#[test]
fn is_allowed_only_over_a_route_set_the_same_way() {
    for (from, to, allowed) in [(3, 4, true), (4, 3, false)] {
        let mut s = waiting(&points_ahead(), 9);
        s.set_route(from, to, RouteKind::Unrestricted);
        s.advance(10.0);
        assert_eq!(second_view(&s).calling_on_allowed, allowed);
        assert_eq!(s.handle(CallOn { at: cell(2, 0) }).ok, allowed);
    }
}

#[test]
fn the_train_runs_on_when_the_calling_on_route_is_cancelled() {
    let mut s = waiting(&points_ahead(), 9);
    call_on(&mut s);
    cancel(&mut s, 2);
    assert!(s.state().routes.is_empty());
    assert!(signal(&s).calling_on);
    assert_arrives_at_bay(&mut s);
}

#[test]
fn an_earlier_route_in_the_way_of_the_train_can_be_cancelled() {
    let mut s = waiting_with_a_route();
    call_on(&mut s);
    cancel(&mut s, 3);
    assert_arrives_at_bay(&mut s);
}

#[test]
fn a_train_that_has_stopped_is_no_longer_called_on() {
    let mut s = waiting(&points_ahead(), 9);
    call_on(&mut s);
    assert_arrives_at_bay(&mut s);
    assert!(!second(&s).calling_on);
}

fn over_a_crossing() -> RailMap {
    named_line("-->LPPPP]", &[(&[4, 5, 6, 7], "Bay")])
}

fn barriers(s: &Session) -> Vec<BarrierState> {
    let crossings = s.view().level_crossings;
    crossings.iter().map(|crossing| crossing.barriers).collect()
}

#[test]
fn the_train_is_held_at_the_signal_until_the_barriers_are_down() {
    let mut s = waiting(&over_a_crossing(), 7);
    call_on(&mut s);
    s.advance(29.0);
    assert_eq!(barriers(&s), [BarrierState::Lowering]);
    assert_eq!(second(&s).speed, 0.0);
    assert!(second(&s).calling_on);

    s.advance(3.0);
    assert_eq!(barriers(&s), [BarrierState::Down]);
    assert!(second(&s).speed > 0.0);

    assert_arrives_at_bay(&mut s);
    assert_eq!(s.state().counters.crashed_trains, 0.0);
    assert_eq!(s.state().counters.spads, 0.0);
}

#[test]
fn the_train_is_still_held_when_the_session_is_saved_and_resumed() {
    let map = over_a_crossing();
    let mut s = waiting(&map, 7);
    call_on(&mut s);
    s.advance(10.0);
    let mut resumed = Session::new(EngineOptions {
        snapshot: Some(s.snapshot()),
        ..EngineOptions::new(&map, s.timetable().clone())
    });
    resumed.order(Run);
    resumed.advance(15.0);
    assert_eq!(second(&resumed).speed, 0.0);
    resumed.advance(120.0);
    assert_eq!(second(&resumed).working.at.as_deref(), Some("Bay"));
    assert_eq!(resumed.state().counters.crashed_trains, 0.0);
}
