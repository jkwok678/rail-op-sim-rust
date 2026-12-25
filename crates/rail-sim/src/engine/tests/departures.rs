//! Signals behind a train that has left the railway.

use rail_core::map::RailMap;
use rail_core::timetable::TrainSpec;

use crate::clock::SIM_DT;
use crate::fixtures::play::*;
use crate::fixtures::{Session, TRAIN, cell, one_way_line, session, signalled_loop};
use crate::types::{CommandResult, RouteKind, SimCommand, TrainId};

/// Signals for rightward running at 2, 4 and 6, and an exit at 8, 300 m from the last.
fn three_signals() -> RailMap {
    one_way_line("X->->->-X")
}

fn aspect_at(s: &Session, gx: i32) -> i32 {
    let signals = s.view().signals;
    let signal = signals.iter().find(|signal| signal.gx == gx);
    signal.unwrap().aspect
}

/// Runs a train off the railway, and gives its speed as it left.
fn leave(s: &mut Session, id: TrainId) -> f64 {
    let mut speed = 0.0;
    for _ in 0..6000 {
        let Some(train) = s.state().trains.find(id) else {
            return speed;
        };
        speed = train.speed;
        s.advance(SIM_DT);
    }
    panic!("the train never left");
}

struct Run<'a> {
    map: RailMap,
    signals: &'a [i32],
    exit: i32,
    last_kind: RouteKind,
    max_speed_kmh: f64,
}

impl Default for Run<'_> {
    fn default() -> Self {
        Self {
            map: three_signals(),
            signals: &[2, 4, 6],
            exit: 8,
            last_kind: RouteKind::Auto,
            max_speed_kmh: 72.0,
        }
    }
}

struct Departed {
    s: Session,
    speed: f64,
    left: f64,
}

impl Departed {
    /// The aspect of a signal, `seconds` after the train left.
    fn aspect_after(&mut self, seconds: f64, gx: i32) -> i32 {
        self.s.advance(self.left + seconds - self.s.state().time);
        aspect_at(&self.s, gx)
    }

    /// Seconds from the train leaving to the first signal clearing.
    fn first(&self) -> f64 {
        self.s.state().departures[0].clears_at[0] - self.left
    }
}

/// Runs one train from the left, over a route from each signal, and out by the exit.
fn departed(run: Run<'_>) -> Departed {
    let mut s = session(&run.map);
    let spec = TrainSpec {
        max_speed_kmh: run.max_speed_kmh,
        ..TRAIN
    };
    let id = s.add_train_as(cell(0, 0), cell(1, 0), &spec);
    for pair in run.signals.windows(2) {
        s.set_route(pair[0], pair[1], RouteKind::Auto);
    }
    let last = *run.signals.last().unwrap();
    s.set_route(last, run.exit, run.last_kind);
    s.handle(SimCommand::Run);
    let speed = leave(&mut s, id);
    let left = s.state().time;
    Departed { s, speed, left }
}

#[test]
fn signals_clear_in_turn_as_the_train_passes_those_outside() {
    let mut run = departed(Run::default());
    assert!(close(run.speed, 20.0));
    // The last signal is 300 m back, so 900 m more makes the first 1200 m section.
    for (seconds, showing) in [
        (0.0, [1, 0]),
        (44.0, [1, 0]),
        (46.0, [2, 1]),
        (104.0, [2, 1]),
        (106.0, [3, 2]),
        (164.0, [3, 2]),
        (166.0, [3, 3]),
    ] {
        let seen = [4, 6].map(|gx| run.aspect_after(seconds, gx));
        assert_eq!(seen, showing, "after {seconds} s");
    }
}

#[test]
fn each_step_takes_a_minute_behind_a_slow_train() {
    let mut run = departed(Run {
        max_speed_kmh: 20.0,
        ..Run::default()
    });
    assert!(close(run.speed, 20.0 / 3.6));
    let after = [59.0, 61.0, 119.0, 121.0, 179.0, 181.0];
    let seen = after.map(|seconds| run.aspect_after(seconds, 6));
    assert_eq!(seen, [0, 1, 1, 2, 2, 3]);
}

#[test]
fn the_first_section_is_measured_from_the_last_signal() {
    // The train runs at least 100 m on when the last signal is far back.
    let far = departed(Run {
        map: one_way_line("X->--------------X"),
        signals: &[2],
        exit: 17,
        ..Run::default()
    });
    assert!(close(far.first(), 100.0 / 20.0));
    // One route may pass several signals.
    let one_route = departed(Run {
        signals: &[2],
        ..Run::default()
    });
    assert!(close(one_route.first(), (1200.0 - 300.0) / 20.0));
    // It goes only as far back as the nearest points.
    let points = departed(Run {
        map: signalled_loop(true),
        signals: &[1, 3],
        ..Run::default()
    });
    assert!(close(points.first(), (1200.0 - 300.0) / 20.0));
}

#[test]
fn another_train_by_the_same_exit_starts_it_again() {
    let mut run = departed(Run::default());
    assert_eq!(run.aspect_after(200.0, 6), 3);
    let next = run.s.add_train(cell(0, 0), cell(1, 0));
    leave(&mut run.s, next);
    assert_eq!(run.s.state().departures.len(), 1);
    assert_eq!(aspect_at(&run.s, 6), 0);
}

#[test]
fn signals_clear_at_once_behind_a_train_that_left_by_a_preferred_route() {
    let Departed { mut s, .. } = departed(Run {
        last_kind: RouteKind::Preferred,
        ..Run::default()
    });
    assert!(s.state().departures.is_empty());
    s.set_route(6, 8, RouteKind::Auto);
    s.advance(1.0);
    assert_eq!(aspect_at(&s, 6), 3);
}

fn cancel(gx: i32) -> SimCommand {
    SimCommand::CancelRoute {
        at: cell(gx, 0),
        lock: false,
    }
}

#[test]
fn signals_clear_at_once_when_the_route_is_cancelled_and_set_again() {
    for kind in [RouteKind::Auto, RouteKind::Preferred] {
        let Departed { mut s, .. } = departed(Run::default());
        assert_eq!(aspect_at(&s, 6), 0);
        s.handle(cancel(6));
        assert!(s.state().departures.is_empty());
        s.set_route(6, 8, kind);
        s.advance(1.0);
        assert_eq!(aspect_at(&s, 6), 3);
    }
}

#[test]
fn the_train_is_forgotten_when_part_of_its_route_is_cancelled() {
    let Departed { mut s, .. } = departed(Run {
        signals: &[2],
        ..Run::default()
    });
    assert_eq!(s.state().departures.len(), 1);
    assert_eq!(s.handle(cancel(3)), CommandResult::done());
    assert!(s.state().departures.is_empty());
    assert_eq!(aspect_at(&s, 6), 3);
}
