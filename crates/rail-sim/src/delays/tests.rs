use super::*;
use crate::context::testing::{Bench, state_drawing, train};
use crate::random::seed_random;
use crate::types::RandomState;

/// Written by Node 22: the seconds for each draw from 1 up, for minor, moderate and major delays.
const FROM_NODE: &str = include_str!("node-delays.txt");

const NOW: SimTime = 22_200.0;
/// why: 3 * ln(3000 / 300) is 6.908 minutes.
const MODERATE_300: f64 = 414.0;

/// A train that has just arrived, booked away `booked_in` seconds from now.
struct Arrival {
    mode: DisruptionLevel,
    booked_in: f64,
    dwell: f64,
    had: f64,
    last_delay_at: Option<SimTime>,
    draws: Vec<(f64, f64)>,
}

const NO_DRAW: RandomState = [1, 2, 3, 4];

impl Arrival {
    fn drawing(mode: DisruptionLevel, r: f64) -> Self {
        Self {
            mode,
            booked_in: 0.0,
            dwell: 0.0,
            had: 0.0,
            last_delay_at: None,
            draws: vec![(r, DRAWS)],
        }
    }

    fn moderate(r: f64) -> Self {
        Self::drawing(DisruptionLevel::Moderate, r)
    }

    /// The session after, the train's delay and how late it may leave.
    fn stop(&self) -> (Bench, f64, f64) {
        let mut bench = Bench::new("X--X");
        let mut train = train(1);
        train.delay_s = self.had;
        train.working.last_action_at = NOW;
        let id = train.id;
        bench.state.trains.push(train);
        bench.state.time = NOW;
        bench.state.delay_mode = self.mode;
        bench.state.last_delay_at = self.last_delay_at;
        bench.state.random = if self.draws.is_empty() {
            NO_DRAW
        } else {
            state_drawing(&self.draws)
        };
        let booked = NOW + self.booked_in;
        let stop = BookedStop {
            location: "Old Street",
            arrived_at: Some(NOW),
            booked,
            dwell: self.dwell,
            release_at: booked.max(NOW + self.dwell),
        };
        let release = delay_departure(&mut bench.ctx(), id, stop);
        let delay = bench.state.trains[id].delay_s;
        (bench, delay, release - booked)
    }
}

#[test]
fn every_draw_agrees_with_node() {
    let modes = &DisruptionLevel::ALL[1..];
    assert_eq!(FROM_NODE.lines().count(), modes.len());
    for (mode, line) in modes.iter().zip(FROM_NODE.lines()) {
        let chance = chance_of(*mode).unwrap();
        let mut r = 0.0;
        for expected in line.split(' ') {
            r += 1.0;
            let expected: f64 = expected.parse().unwrap();
            assert_eq!(drawn_seconds(&chance, r), expected, "{mode:?} {r}");
        }
        assert_eq!(r, chance.cutoff - 1.0);
    }
}

#[test]
fn a_draw_gives_its_seconds() {
    use DisruptionLevel::{Major, Minor, Moderate};
    for (mode, r, seconds) in [
        (Minor, 1.0, 684.0),
        (Minor, 1100.0, 0.0),
        (Minor, 2000.0, 0.0),
        (Moderate, 300.0, MODERATE_300),
        (Moderate, 0.0, 0.0),
        (Moderate, 3000.0, 0.0),
        (Major, 1.0, 2938.0),
        (Major, 3499.0, 0.0),
    ] {
        let mut arrival = Arrival::drawing(mode, r);
        if seconds >= 600.0 {
            arrival.draws.push((0.0, 24.0));
        }
        let (_, delay, late) = arrival.stop();
        assert_eq!((delay, late), (seconds, seconds), "{mode:?} {r}");
    }
}

#[test]
fn gives_nothing_in_the_five_minutes_after_a_delay_to_any_train() {
    for (ago, delay) in [(300.0, 0.0), (301.0, MODERATE_300)] {
        let arrival = Arrival {
            last_delay_at: Some(NOW - ago),
            ..Arrival::moderate(300.0)
        };
        assert_eq!(arrival.stop().1, delay);
    }
}

#[test]
fn takes_the_booked_stand_off_then_counts_what_is_left_from_the_arrival() {
    let arrival = Arrival {
        booked_in: 100.0,
        ..Arrival::moderate(300.0)
    };
    let (bench, delay, late) = arrival.stop();
    assert_eq!(late, MODERATE_300 - 100.0 - 100.0);
    assert_eq!(delay, late);
    assert!(bench.log_texts()[0].contains("by 3 minutes"));
}

#[test]
fn takes_the_shortest_dwell_off_a_train_that_is_already_late() {
    let arrival = Arrival {
        booked_in: -600.0,
        dwell: 60.0,
        ..Arrival::moderate(300.0)
    };
    assert_eq!(arrival.stop().2, 600.0 + MODERATE_300 - 60.0);
}

#[test]
fn comes_to_nothing_within_the_booked_stand() {
    let arrival = Arrival {
        booked_in: 20.0 * 60.0,
        ..Arrival::drawing(DisruptionLevel::Minor, 1.0)
    };
    let (bench, delay, late) = arrival.stop();
    assert_eq!((delay, late), (0.0, 0.0));
    assert_eq!(bench.state.last_delay_at, None);
    assert!(bench.state.messages.is_empty());
}

#[test]
fn shrinks_a_delay_the_train_brought_and_adds_only_what_is_over_it() {
    let bringing = |r| Arrival {
        booked_in: -400.0,
        dwell: 60.0,
        had: 400.0,
        ..Arrival::moderate(r)
    };
    assert_eq!(bringing(0.0).stop().1, 340.0);
    let (bench, delay, _) = bringing(300.0).stop();
    assert_eq!(delay, MODERATE_300 - 60.0);
    // why: only 14 seconds of it is new, so it is not reported.
    assert!(bench.log.lines.is_empty());
}

#[test]
fn forgets_a_delay_the_train_has_since_made_up() {
    let arrival = Arrival {
        booked_in: 30.0,
        had: 400.0,
        ..Arrival::moderate(0.0)
    };
    assert_eq!(arrival.stop().1, 0.0);
}

#[test]
fn keeps_shrinking_once_the_setting_is_off_and_draws_nothing() {
    let arrival = Arrival {
        mode: DisruptionLevel::None,
        booked_in: -400.0,
        dwell: 60.0,
        had: 400.0,
        last_delay_at: None,
        draws: Vec::new(),
    };
    let (bench, delay, _) = arrival.stop();
    assert_eq!(delay, 340.0);
    assert_eq!(bench.state.random, NO_DRAW);
}

#[test]
fn a_train_that_started_here_is_not_delayed() {
    let mut bench = Bench::new("X--X");
    let mut train = train(1);
    train.delay_s = 100.0;
    let id = train.id;
    bench.state.trains.push(train);
    bench.state.delay_mode = DisruptionLevel::Major;
    let stop = BookedStop {
        location: "Old Street",
        arrived_at: None,
        booked: NOW,
        dwell: 30.0,
        release_at: NOW,
    };
    assert_eq!(delay_departure(&mut bench.ctx(), id, stop), NOW);
    assert_eq!(bench.state.trains[id].delay_s, 0.0);
    assert_eq!(bench.state.random, seed_random(0));
}

#[test]
fn is_told_as_railos_does() {
    use DisruptionLevel::{Major, Minor, Moderate};
    // why: 1.5 * ln(2000 / 800) is 82 seconds.
    for (mode, r, reason, by, why) in [
        (Minor, 800.0, None, "1 minute", "of a minor technical issue"),
        (Moderate, 300.0, None, "6 minutes", "of a minor problem"),
        (Major, 1.0, Some(0.0), "48 minutes", "a driver is awaited"),
        (
            Major,
            1.0,
            Some(23.0),
            "48 minutes",
            "of a shortage of on train crew",
        ),
    ] {
        let mut arrival = Arrival::drawing(mode, r);
        arrival.draws.extend(reason.map(|reason| (reason, 24.0)));
        let (bench, ..) = arrival.stop();
        let screen = format!("1A01 delayed at Old Street by {by}");
        let [line] = bench.log.lines.as_slice() else {
            panic!("not one line");
        };
        assert_eq!(line.time, NOW);
        assert_eq!(line.level, LogLevel::Warning);
        assert_eq!(
            line.text,
            format!("06:10:00 WARNING: {screen} because {why}")
        );
        assert_eq!(line.screen, Some(format!("06:10:00: {screen}")));
        assert_eq!(bench.message_texts(), [format!("{screen} because {why}")]);
        assert_eq!(bench.state.last_delay_at, Some(NOW));
    }
}

#[test]
fn the_delays_of_departures_add_to_whole_seconds() {
    let mut bench = Bench::new("X--X");
    let mut train = train(1);
    train.delay_s = 20.0;
    let id = train.id;
    bench.state.trains.push(train);
    for _ in 0..3 {
        count_delay(&mut bench.ctx(), id);
    }
    assert_eq!(bench.state.counters.random_delay_mins, 1.0);
}

#[test]
fn logs_a_change_of_the_setting_and_only_a_change() {
    use DisruptionLevel::{Major, Minor, None};
    let mut bench = Bench::new("X--X");
    for mode in [None, Minor, Minor, Major, None] {
        let result = set_delay_mode(&mut bench.ctx(), mode);
        assert_eq!(result, CommandResult::done());
    }
    assert_eq!(
        bench.log_texts(),
        [
            "06:00:00: Minor random delays selected",
            "06:00:00: Major random delays selected",
            "06:00:00: No random delays selected",
        ]
    );
}
