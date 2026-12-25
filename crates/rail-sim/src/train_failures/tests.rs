use super::*;
use crate::context::testing::{Bench, train};
use crate::fixtures::{line, name_cells};
use crate::graph::{NodeId, Seg, build_graph};

fn on(node: u32) -> Vec<Seg> {
    vec![Seg {
        node: NodeId(node),
        entry: 3,
        exit: 5,
    }]
}

fn bench_with(train: Train) -> Bench {
    let mut bench = Bench::new("X----X");
    bench.state.trains.push(train);
    bench.state.train_failure_hours = 1.0;
    bench.chances.train_failure_steps_per_hour = 1.0;
    bench
}

fn fails(train: Train) -> bool {
    let mut bench = bench_with(train);
    fail_trains(&mut bench.ctx());
    bench.state.trains[TrainId(1)].failed
}

fn moving() -> Train {
    Train {
        segs: on(1),
        speed: 5.0,
        ..train(1)
    }
}

fn driven(speed: f64) -> Train {
    Train {
        speed,
        control: TrainControl::Signaller {
            order: crate::types::SignallerOrder::Move,
            restore_location: None,
            allowed_red_signal_node: None,
        },
        ..moving()
    }
}

#[test]
fn hours_are_set_only_before_the_clock_starts_and_only_whole_up_to_9999() {
    let mut bench = Bench::new("X----X");
    for hours in [-1.0, 1.5, 10_000.0, f64::NAN, f64::INFINITY] {
        let refused = set_train_failure_rate(&mut bench.ctx(), hours);
        let message = "The hours must be a whole number from 0 to 9999.";
        assert_eq!(refused, CommandResult::refused(message));
    }
    let done = set_train_failure_rate(&mut bench.ctx(), 9999.0);
    assert_eq!(done, CommandResult::done());
    bench.state.run = RunState::Running;
    assert!(!set_train_failure_rate(&mut bench.ctx(), 5.0).ok);
    assert_eq!(bench.state.train_failure_hours, 9999.0);
}

#[test]
fn nothing_is_drawn_at_0() {
    let mut bench = bench_with(moving());
    bench.state.train_failure_hours = 0.0;
    let before = bench.state.random;
    fail_trains(&mut bench.ctx());
    assert_eq!(bench.state.random, before);
}

#[test]
fn failures_come_out_right_on_average() {
    let mut bench = bench_with(moving());
    bench.state.train_failure_hours = 2.0;
    bench.chances.train_failure_steps_per_hour = 25.0;
    for _ in 0..5000 {
        fail_trains(&mut bench.ctx());
        bench.state.trains[TrainId(1)].failed = false;
    }
    let count = bench.state.counters.train_failures;
    // 1 in 50 of 5,000, give or take three standard deviations.
    assert!((71.0..130.0).contains(&count), "{count}");
}

#[test]
fn a_failure_is_logged_shown_and_counted_and_ends_calling_on() {
    let mut bench = bench_with(Train {
        calling_on: true,
        allowed_call_on_node: Some(NodeId(3)),
        ..moving()
    });
    bench.state.calling_on_signals = vec![NodeId(3)];
    fail_trains(&mut bench.ctx());
    assert_eq!(
        bench.message_texts(),
        ["1A01 has suffered an onboard power failure at (1, 0)"]
    );
    assert_eq!(
        bench.log_texts(),
        ["06:00:00 WARNING: 1A01 suffered an onboard power failure at (1, 0)"]
    );
    assert_eq!(bench.state.counters.train_failures, 1.0);
    assert!(bench.state.calling_on_signals.is_empty());
    let failed = &bench.state.trains[TrainId(1)];
    assert!(failed.failed && !failed.calling_on);
}

#[test]
fn a_train_on_an_exit_or_held_by_the_signaller_is_spared() {
    assert!(fails(moving()));
    assert!(!fails(Train {
        segs: on(0),
        ..moving()
    }));
    assert!(!fails(driven(0.0)));
    assert!(fails(driven(1.0)));
}

#[test]
fn the_nearest_name_to_the_front_says_where() {
    let mut map = line("X-P---X");
    name_cells(&mut map, &[2], 0, "Old Street");
    let graph = build_graph(&map);
    let standing = |nodes: &[u32]| Train {
        segs: nodes.iter().flat_map(|&node| on(node)).collect(),
        ..train(1)
    };
    assert_eq!(failure_place(&graph, &standing(&[2, 3])), "Old Street");
    assert_eq!(failure_place(&graph, &standing(&[3, 4])), "(4, 0)");
    assert_eq!(failure_place(&graph, &standing(&[])), "the railway");
}
