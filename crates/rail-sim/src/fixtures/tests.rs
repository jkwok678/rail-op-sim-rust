use rail_core::map::connectivity::connectivity_report;
use rail_core::timetable::FinishRemainHere;

use super::*;

/// What stops a fixture railway being complete, but for labels and unset loops.
fn faults(map: &RailMap) -> usize {
    let report = connectivity_report(map);
    report.dangling.len() + report.unpaired_linked.len() + report.broken_routes.len()
}

#[test]
fn every_railway_is_joined_up() {
    for map in [
        line("X-P>L<s-X"),
        line("[--]"),
        one_way_line("X>-X"),
        linked_line(true),
        passing_loop(),
        signalled_loop(true),
        signalled_loop(false),
        crossover_points(),
        crossing_lines(false),
        crossing_lines(true),
        crossed_diagonals(false),
        crossed_diagonals(true),
    ] {
        assert_eq!(faults(&map), 0, "{:?}", connectivity_report(&map));
    }
    let apart = connectivity_report(&linked_line(false));
    assert_eq!(apart.unpaired_linked.len(), 2);
}

#[test]
fn a_line_is_preferred_one_way_or_both() {
    let pairs = |map: &RailMap| {
        let track = map.track(track_at(map, 1, 0)).unwrap();
        track.preferred_directions().len()
    };
    assert_eq!(pairs(&line("X-X")), 2);
    assert_eq!(pairs(&one_way_line("X-X")), 1);
}

#[test]
fn a_service_brings_its_own_train() {
    let stay = Action::FinishRemainHere(FinishRemainHere { warning: None });
    let timetable = timetable(vec![service("1A01", vec![stay])]);
    assert_eq!(timetable.start_time, 21_600.0);
    assert_eq!(timetable.services[0].train, Some(TRAIN));
}
