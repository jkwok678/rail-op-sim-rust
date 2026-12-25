use super::*;

fn repeating(reference: &str, count: i64) -> Service {
    serde_json::from_value(json!({
        "ref": reference,
        "repeat": { "intervalMinutes": 5, "headcodeIncrement": 1, "count": count },
        "actions": [],
    }))
    .unwrap()
}

fn timetable(services: Vec<Service>) -> Timetable {
    Timetable {
        services,
        ..create_empty_timetable(0.0)
    }
}

const LAST: i64 = MAX_RUNS as i64 - 1;

#[test]
fn every_run_of_every_service_is_counted() {
    let two = timetable(vec![repeating("1A00", 2), repeating("2B00", 0)]);
    assert_eq!(run_total(&two), 4);
    let huge = timetable(vec![
        repeating("1A00", i64::MAX),
        repeating("2B00", i64::MAX),
    ]);
    assert_eq!(run_total(&huge), u64::MAX);
}

#[test]
fn repeats_expand_to_the_limit_and_no_further() {
    let at = |count| timetable(vec![repeating("1A00", count)]);
    assert_eq!(
        repeat_group(&at(LAST), "1A00").unwrap().services_after,
        MAX_RUNS
    );
    assert_eq!(
        expand_repeats(&at(LAST), "1A00").unwrap().services.len() as u64,
        MAX_RUNS
    );
    assert_eq!(expand_repeats(&at(LAST + 1), "1A00"), None);
    // why: the services it does not replace count too.
    let beside = timetable(vec![repeating("1A00", LAST), repeating("2B00", 0)]);
    assert_eq!(expand_repeats(&beside, "1A00"), None);
}

#[test]
fn a_huge_count_elsewhere_does_not_stop_a_small_expansion() {
    let two = timetable(vec![repeating("1A00", 2), repeating("2B00", i64::MAX)]);
    assert_eq!(expand_repeats(&two, "1A00").unwrap().services.len(), 4);
}

#[test]
fn the_largest_count_is_looked_at_without_making_its_runs() {
    let huge = timetable(vec![repeating("1A00", i64::MAX)]);
    validate_timetable(&huge, None);
    assert_eq!(
        repeat_group(&huge, "1A00").unwrap().services_after,
        i64::MAX as u64
    );
    assert_eq!(expand_repeats(&huge, "1A00"), None);
}
