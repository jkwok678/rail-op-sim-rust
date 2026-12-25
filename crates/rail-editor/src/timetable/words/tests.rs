use rail_core::timetable::{repeat_group, validate_timetable};

use super::*;

fn timetable() -> Timetable {
    serde_json::from_value(serde_json::json!({
        "version": 1,
        "startTime": 0.0,
        "services": [
            { "ref": "1A01", "repeat": { "intervalMinutes": 30.0, "headcodeIncrement": 2, "count": 2 },
              "actions": [
                { "kind": "stop", "location": "Ashfield", "depart": 21_600.0 },
                { "kind": "pass", "location": "", "time": 21_700.0 },
                { "kind": "stop", "location": "Barton", "arrive": 21_900.0, "depart": 21_960.0 },
                { "kind": "finishRemainHere" },
              ] },
            { "ref": "2B01", "description": "", "actions": [] },
        ],
    }))
    .unwrap()
}

#[test]
fn a_service_is_summed_up_by_its_time_and_ends() {
    let mut tt = timetable();
    assert_eq!(
        summarise_service(&tt.services[0]),
        "06:00 Ashfield \u{2192} Barton"
    );
    tt.services[0].actions.truncate(1);
    assert_eq!(summarise_service(&tt.services[0]), "06:00 Ashfield");
    assert_eq!(summarise_service(&tt.services[1]), "");
    tt.services[1].description = None;
    assert_eq!(summarise_service(&tt.services[1]), "\u{2014}");
}

#[test]
fn the_buttons_say_why_they_will_not_act() {
    let tt = timetable();
    assert!(reverse_hint(&tt.services[1], false).starts_with("Only a service"));
    assert!(reverse_hint(&tt.services[0], true).starts_with("Fix this"));
    assert!(reverse_hint(&tt.services[0], false).starts_with("Add this"));

    let group = repeat_group(&tt, "1A01");
    assert_eq!(refusal_of(group.as_ref(), false), None);
    assert_eq!(
        refusal_of(group.as_ref(), true).as_deref(),
        Some("Fix the timetable's problems before expanding repeats")
    );
    assert_eq!(
        refusal_of(None, false).as_deref(),
        Some("This service does not repeat")
    );
    assert_eq!(
        outcome_of("1A01", &group.unwrap()),
        "1A01 will become 3 services."
    );
}

#[test]
fn the_time_before_an_action_is_when_the_one_above_ends() {
    let tt = timetable();
    assert_eq!(time_before(&tt.services[0], 0), None);
    assert_eq!(time_before(&tt.services[0], 3), Some(21_960.0));
}

#[test]
fn a_timetable_with_no_services_or_an_error_cannot_be_run() {
    let mut tt = timetable();
    assert_eq!(
        unusable_timetable_reason(&tt, &validate_timetable(&tt, None)),
        Some("Fix the timetable's errors first")
    );
    assert_eq!(unusable_timetable_reason(&tt, &[]), None);
    tt.services.clear();
    assert_eq!(
        unusable_timetable_reason(&tt, &[]),
        Some("Write a timetable first")
    );
}
