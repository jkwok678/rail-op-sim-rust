use super::mark_of;
use crate::context::testing::train;
use crate::log::LineMark;
use crate::types::{ActionReminder, Train};

fn reminded(index: usize, departure: bool) -> Train {
    let mut train = train(1);
    train.action_reminders = vec![ActionReminder {
        service: "1A01".to_owned(),
        index,
        departure,
    }];
    train
}

#[test]
fn a_reminder_is_given_once() {
    let mut train = reminded(0, false);
    assert_eq!(mark_of(&mut train, false, false), LineMark::Reminder);
    assert_eq!(mark_of(&mut train, false, false), LineMark::None);
}

#[test]
fn one_on_the_departure_waits_for_it_and_one_on_the_arrival_is_still_due_then() {
    let mut on_departure = reminded(0, true);
    assert_eq!(mark_of(&mut on_departure, false, false), LineMark::None);
    assert_eq!(mark_of(&mut on_departure, false, true), LineMark::Reminder);
    let mut on_arrival = reminded(0, false);
    assert_eq!(mark_of(&mut on_arrival, false, true), LineMark::Reminder);
}

#[test]
fn another_action_or_service_is_not_reminded() {
    let mut later = reminded(1, false);
    assert_eq!(mark_of(&mut later, false, true), LineMark::None);
    let mut other = reminded(0, false);
    other.working.service = "2B01".to_owned();
    assert_eq!(mark_of(&mut other, false, true), LineMark::None);
}

#[test]
fn a_warned_action_is_a_warning_and_keeps_the_reminder() {
    let mut train = reminded(0, false);
    assert_eq!(mark_of(&mut train, true, false), LineMark::Warning);
    assert_eq!(train.action_reminders.len(), 1);
}
