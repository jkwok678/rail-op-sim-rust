use super::*;
use crate::chances::ByLevel;
use crate::context::testing::{Bench, SIX};
use crate::random::seed_random;

const ALWAYS: ByLevel = ByLevel {
    minor: 1.0,
    moderate: 1.0,
    major: 1.0,
};

fn failing(track: &str) -> Bench {
    let mut bench = Bench::new(track);
    bench.chances.points = ALWAYS;
    bench.chances.signal = ALWAYS;
    bench.state.failure_mode = DisruptionLevel::Major;
    bench
}

fn break_at(bench: &mut Bench, node: NodeId, minutes: f64) {
    bench.state.failures.push(Failure {
        node,
        failed_at: bench.state.time,
        repair_at: bench.state.time + minutes * 60.0,
    });
}

#[test]
fn a_repair_comes_after_10_to_179_whole_minutes() {
    for seed in 0..500 {
        let mut bench = failing("X-Y-X");
        bench.state.random = seed_random(seed);
        record_failure(&mut bench.ctx(), NodeId(2), "Broken.");
        let failure = &bench.state.failures[0];
        let minutes = (failure.repair_at - failure.failed_at) / 60.0;
        assert_eq!(failure.failed_at, SIX);
        assert_eq!(minutes, minutes.trunc());
        assert!((10.0..=179.0).contains(&minutes), "{minutes}");
    }
}

#[test]
fn a_repair_is_told_one_at_a_time() {
    let mut bench = failing("X-Y-S-X");
    break_at(&mut bench, NodeId(2), 1.0);
    break_at(&mut bench, NodeId(4), 1.0);
    repair_due(&mut bench.ctx());
    assert_eq!(bench.state.failures.len(), 2);

    bench.state.time += 60.0;
    repair_due(&mut bench.ctx());
    assert_eq!(bench.state.failures.len(), 1);
    assert_eq!(
        bench.message_texts(),
        ["Points at (2, 0) restored to full working order."]
    );
    let line = &bench.log.lines[0];
    let told = "06:01:00: Points at (2, 0) restored to full working order";
    assert_eq!(line.level, LogLevel::Info);
    assert_eq!(line.text, told);
    assert_eq!(line.screen.as_deref(), Some(told));

    repair_due(&mut bench.ctx());
    assert!(bench.state.failures.is_empty());
}

#[test]
fn a_repair_is_named_in_bands() {
    use RepairBand::{
        OverTwoHours, UnderHalfHour, UnderHour, UnderTenMinutes, UnderTwoHours, Unknown,
    };
    for (since, left, band) in [
        (0.0, 10.0, Unknown),
        (5.0, 5.0, Unknown),
        (5.0, 170.0, Unknown),
        (5.1, 4.9, UnderTenMinutes),
        (6.0, 10.0, UnderTenMinutes),
        (6.0, 10.1, UnderHalfHour),
        (6.0, 30.0, UnderHalfHour),
        (6.0, 30.1, UnderHour),
        (6.0, 60.0, UnderHour),
        (6.0, 60.1, UnderTwoHours),
        (6.0, 120.0, UnderTwoHours),
        (6.0, 120.1, OverTwoHours),
    ] {
        let failure = Failure {
            node: NodeId(0),
            failed_at: 0.0,
            repair_at: (since + left) * 60.0,
        };
        assert_eq!(repair_band(&failure, since * 60.0), band, "{since} {left}");
    }
}

#[test]
fn a_signal_fails_once_and_does_not_slow_trains() {
    let mut bench = failing("X-S-Y-X");
    let signal = NodeId(2);
    let message = "Signal at (2, 0) failed when changing aspect. Trains can only pass under signaller control.";
    assert_eq!(
        signal_fails(&mut bench.ctx(), signal).as_deref(),
        Some(message)
    );
    assert_eq!(bench.message_texts(), [message]);
    let line = &bench.log.lines[0];
    assert_eq!(line.text, "06:00:00 WARNING: Signal failed at (2, 0)");
    assert_eq!(
        line.screen.as_deref(),
        Some("06:00:00: Signal failed at (2, 0)")
    );

    let random = bench.state.random;
    assert_eq!(signal_fails(&mut bench.ctx(), signal), None);
    assert_eq!(bench.state.random, random);

    let points = NodeId(4);
    break_at(&mut bench, points, 60.0);
    assert!(!slows_trains(&bench.graph, &bench.state, signal));
    assert!(slows_trains(&bench.graph, &bench.state, points));
}

#[test]
fn the_setting_is_logged_once_for_each_change() {
    let mut bench = Bench::new("X-X");
    let modes = DisruptionLevel::ALL.into_iter();
    for mode in modes.chain([DisruptionLevel::Major, DisruptionLevel::None]) {
        set_failure_mode(&mut bench.ctx(), mode);
    }
    assert_eq!(
        bench.log_texts(),
        [
            "06:00:00: Minor random failures selected",
            "06:00:00: Moderate random failures selected",
            "06:00:00: Major random failures selected",
            "06:00:00: No random failures selected",
        ]
    );
}

#[test]
fn draws_nothing_while_off() {
    let mut bench = failing("X-Y-X");
    bench.state.failure_mode = DisruptionLevel::None;
    let random = bench.state.random;
    assert!(!fails_now(&mut bench.ctx(), UsedKind::Points));
    assert!(!fails_now(&mut bench.ctx(), UsedKind::Signal));
    assert_eq!(bench.state.random, random);
}
