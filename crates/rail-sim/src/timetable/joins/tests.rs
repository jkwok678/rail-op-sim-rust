use super::{joined_reminder, merge_train_into};
use crate::context::testing::{Bench, train};
use crate::types::{Train, TrainId};

fn merged(into: Train, absorbed: Train) -> Bench {
    let mut bench = Bench::new("X-X");
    bench.state.trains.push(into);
    bench.state.trains.push(absorbed);
    merge_train_into(&mut bench.ctx(), TrainId(1), TrainId(2));
    bench
}

#[test]
fn a_joined_train_has_the_mass_and_length_of_both_and_the_lower_speeds() {
    let mut into = train(1);
    into.brake_rate = 1.5;
    let mut absorbed = train(2);
    absorbed.max_speed = 20.0;
    absorbed.signaller_max_speed = Some(10.0);
    let bench = merged(into, absorbed);
    let joined = &bench.state.trains[TrainId(1)];
    assert_eq!(joined.mass_kg, 200_000.0);
    assert_eq!(joined.length_m, 400.0);
    assert_eq!(joined.brake_rate, 1.25);
    assert_eq!(joined.max_speed, 20.0);
    assert_eq!(joined.signaller_max_speed, Some(10.0));
    assert!(bench.state.trains.find(TrainId(2)).is_none());
}

#[test]
fn a_failed_part_adds_no_power_to_a_working_one() {
    let mut absorbed = train(2);
    absorbed.failed = true;
    let bench = merged(train(1), absorbed.clone());
    let joined = &bench.state.trains[TrainId(1)];
    assert_eq!((joined.power_w, joined.failed), (1_000_000.0, false));

    let mut into = train(1);
    into.failed = true;
    let bench = merged(into, absorbed);
    let joined = &bench.state.trains[TrainId(1)];
    assert_eq!((joined.power_w, joined.failed), (2_000_000.0, true));
}

#[test]
fn both_reminders_are_kept() {
    let joined = |a, b| joined_reminder(a, b);
    assert_eq!(joined(Some("a"), Some("b")).as_deref(), Some("a; b"));
    assert_eq!(joined(None, Some("b")).as_deref(), Some("b"));
    assert_eq!(joined(Some("a"), None).as_deref(), Some("a"));
}
