use rail_sim::types::RunState;
use rail_sim::view_types::{DisruptionsView, SimView};

use super::*;
use crate::test_fixtures::sim_view;

fn view(run: RunState, hours: f64) -> SimView {
    let base = sim_view();
    SimView {
        run,
        disruptions: DisruptionsView {
            train_failure_hours: hours,
            ..base.disruptions.clone()
        },
        ..base
    }
}

#[test]
fn takes_up_to_four_digits() {
    assert_eq!(parse_failure_hours("1a2 3-45"), ("1234".to_owned(), 1234.0));
    assert_eq!(parse_failure_hours("x"), (String::new(), 0.0));
}

#[test]
fn can_be_set_before_the_start_and_shows_afterwards_only_if_on() {
    let rate = |run, hours| failure_rate(Some(&view(run, hours)));
    assert_eq!(
        rate(RunState::Prestart, 0.0),
        FailureRate::Input(String::new())
    );
    assert_eq!(
        rate(RunState::Prestart, 24.0),
        FailureRate::Input("24".to_owned())
    );
    assert_eq!(rate(RunState::Paused, 0.0), FailureRate::Hidden);
    assert_eq!(
        rate(RunState::Running, 24.0),
        FailureRate::Shown("24".to_owned())
    );
    assert_eq!(failure_rate(None), FailureRate::Hidden);
}

#[test]
fn names_the_levels() {
    assert_eq!(
        DisruptionLevel::ALL.map(level_label),
        ["None", "Minor", "Moderate", "Major"]
    );
}
