use super::*;
use crate::chances::ByLevel;
use crate::context::testing::{Bench, SIX, state_drawing};
use crate::disruptions::DisruptionLevel;

fn restricting(track: &str, draws: &[(f64, f64)]) -> Bench {
    let mut bench = Bench::new(track);
    bench.chances.track_days = ByLevel {
        minor: 0.0,
        moderate: 0.0,
        major: 0.0,
    };
    bench.state.failure_mode = DisruptionLevel::Major;
    bench.state.random = state_drawing(draws);
    bench
}

#[test]
fn plain_track_is_straight_and_directed_and_not_signals_points_or_ends() {
    let bench = Bench::new("X->SY-]");
    assert_eq!(bench.plain_track, [NodeId(1), NodeId(2), NodeId(5)]);
}

#[test]
fn a_check_comes_with_a_new_minute_on_the_clock_and_once_after_a_jump() {
    let mut bench = restricting("X--X", &[(1.0, 2.0)]);
    let before = bench.state.random;
    for time in [SIX, SIX + 59.9] {
        bench.state.time = time;
        restrict_track(&mut bench.ctx());
        assert_eq!(bench.state.random, before);
    }
    bench.state.time = SIX + 3600.0;
    restrict_track(&mut bench.ctx());
    let after = bench.state.random;
    assert_ne!(after, before);
    assert_eq!(bench.state.track_checked_at, SIX + 3600.0);
    restrict_track(&mut bench.ctx());
    assert_eq!(bench.state.random, after);
    assert!(bench.state.failures.is_empty());
}

#[test]
fn a_restriction_falls_on_one_piece_of_track_and_never_twice() {
    let draws = [(0.0, 2.0), (1.0, 2.0)];
    let mut bench = restricting("X--X", &draws);
    bench.state.time = SIX + 60.0;
    restrict_track(&mut bench.ctx());
    assert!(has_failed(&bench.state, NodeId(2)));
    assert_eq!(
        bench.log_texts(),
        ["06:01:00 WARNING: Temporary Speed Restriction at (2, 0)"]
    );
    assert_eq!(
        bench.message_texts(),
        [
            "Temporary Speed Restriction imposed at (2, 0). Speed limit of 10km/hour applies until track repaired."
        ]
    );

    bench.state.random = state_drawing(&draws);
    bench.state.time = SIX + 120.0;
    restrict_track(&mut bench.ctx());
    assert_eq!(bench.state.failures.len(), 1);
}

#[test]
fn nothing_is_drawn_while_off_or_without_plain_track() {
    for (track, mode) in [
        ("X--X", DisruptionLevel::None),
        ("XSX", DisruptionLevel::Major),
    ] {
        let mut bench = restricting(track, &[]);
        bench.state.failure_mode = mode;
        let before = bench.state.random;
        bench.state.time = SIX + 600.0;
        restrict_track(&mut bench.ctx());
        assert_eq!(bench.state.random, before);
        assert_eq!(bench.state.track_checked_at, SIX);
    }
}
