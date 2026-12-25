use rail_core::map::RailMap;
use rail_core::timetable::{Action, Service, Split};

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::{Session, cell, name_cells, passing_loop, service, t, track_at};
use crate::types::{CommandResult, RunStatus, SimCommand, Train, WaitReason};

/// Four platform cells named Bay, buffers beyond them: room for both portions.
fn bay() -> RailMap {
    named_line("XPPPP]", &[(&[1, 2, 3, 4], "Bay")])
}

/// 1A01, which splits where it starts, and 2B01, which stays where that left it.
fn splitting(rear: i32, front: i32, split_off: Action) -> Vec<Service> {
    vec![
        service(
            "1A01",
            vec![start("06:00", rear, front), split_off, remain_here()],
        ),
        takeover(
            "2B01",
            vec![start_from_split("06:00", "1A01"), remain_here()],
        ),
    ]
}

fn off_front() -> Action {
    Action::FrontSplit(split("06:00", "2B01"))
}

fn train<'a>(s: &'a Session, headcode: &str) -> &'a Train {
    s.train(s.headed(headcode))
}

/// The columns 1A01 and 2B01 have their fronts in.
fn fronts(s: &Session) -> (i32, i32) {
    (front_of(s, "1A01"), front_of(s, "2B01"))
}

#[test]
fn a_front_split_puts_the_new_train_ahead_and_halves_the_old() {
    let (s, log) = run_log(&bay(), splitting(1, 2, off_front()), 60.0);
    assert_eq!(fronts(&s), (2, 4));
    let (rear, front) = (train(&s, "1A01"), train(&s, "2B01"));
    assert_eq!((rear.mass_kg, front.mass_kg), (100_000.0, 100_000.0));
    assert_eq!(front.power_w, rear.power_w);
    assert_eq!(front.brake_rate, rear.brake_rate);
    assert_eq!((rear.length_m, front.length_m), (100.0, 100.0));
    let told = "06:00:30: 1A01 split mass%-Power% = 50-50 from front to 2B01 at Bay";
    assert_eq!(saying(&log, "split"), [told]);
    assert_eq!(
        saying(&log, "2B01 created"),
        ["06:00:30: 2B01 created at Bay"]
    );
}

#[test]
fn a_rear_split_leaves_the_old_train_in_front() {
    let off_rear = Action::RearSplit(split("06:00", "2B01"));
    let (s, log) = run_log(&bay(), splitting(1, 2, off_rear), 60.0);
    assert_eq!(fronts(&s), (4, 2));
    let told = "06:00:30: 1A01 split mass%-Power% = 50-50 from rear to 2B01 at Bay";
    assert_eq!(saying(&log, "split"), [told]);
}

#[test]
fn a_split_shares_mass_and_power_as_the_timetable_says() {
    let unequal = Action::RearSplit(Split {
        mass_percent: Some(70.0),
        power_percent: Some(0.0),
        ..split("06:00", "2B01")
    });
    let (s, log) = run_log(&bay(), splitting(1, 2, unequal), 60.0);
    let (stays, goes) = (train(&s, "1A01"), train(&s, "2B01"));
    assert!(close(stays.mass_kg, 60_000.0));
    assert!(close(goes.mass_kg, 140_000.0));
    assert_eq!((stays.power_w, goes.power_w), (2_000_000.0, 0.0));
    assert!(close(goes.length_m, 140.0));
    assert_eq!(goes.brake_rate, stays.brake_rate);
    let told = "06:00:30: 1A01 split mass%-Power% = 70-0 from rear to 2B01 at Bay";
    assert_eq!(saying(&log, "split"), [told]);
}

#[test]
fn a_split_is_held_where_there_is_no_room_for_two() {
    let map = named_line("XPP", &[(&[1, 2], "Short")]);
    let (s, log) = run_log(&map, splitting(1, 2, off_front()), 120.0);
    assert_eq!(s.state().trains.len(), 1);
    let told = "06:00:30 ERROR: 1A01 failed to split - location too short at Short";
    let short = "failed to split - location too short";
    assert_eq!(saying(&log, short), [told]);
}

#[test]
fn a_split_is_held_by_a_train_on_the_cells_it_needs() {
    let mut services = splitting(1, 2, off_front());
    services.push(service("1C01", vec![start("06:00", 3, 4), remain_here()]));
    let (s, log) = run_log(&bay(), services, 120.0);
    assert_eq!(headcodes(&s), ["1A01", "1C01"]);
    let told = "06:00:30 WARNING: 1A01 unable to split - other train obstructing at Bay";
    assert_eq!(saying(&log, "unable to split"), [told]);
}

#[test]
fn a_long_dwell_lets_the_front_portion_leave_first() {
    let map = named_line("X-PPPP]", &[(&[2, 3, 4, 5], "Bay")]);
    let depart = || standing(120.0, depart("Bay", "06:00"));
    let first = vec![
        start("06:00", 0, 1),
        arrive("Bay", "06:00"),
        off_front(),
        depart(),
        remain_here(),
    ];
    let services = vec![
        service("1A01", first),
        takeover(
            "2B01",
            vec![start_from_split("06:00", "1A01"), depart(), remain_here()],
        ),
    ];
    let (s, _) = run_log(&map, services, 100.0);
    let release_at = |headcode| train(&s, headcode).working.release_at.unwrap();
    assert_eq!(release_at("1A01") - release_at("2B01"), 30.0);
}

#[test]
fn the_dwell_a_split_added_is_gone_by_the_next_stop() {
    let map = named_line("X-PPPP--P-X", &[(&[2, 3, 4, 5], "Bay"), (&[8], "Park")]);
    let first = vec![
        start("06:00", 0, 1),
        arrive("Bay", "06:00"),
        off_front(),
        standing(120.0, depart("Bay", "06:00")),
        standing(30.0, stop("Park", "06:00", "06:00")),
        finish_exit("06:20", 10),
    ];
    let second = vec![
        start_from_split("06:00", "1A01"),
        depart("Bay", "06:00"),
        finish_exit("06:20", 10),
    ];
    let services = vec![service("1A01", first), takeover("2B01", second)];
    let (_, log) = run_log(&map, services, 600.0);
    let time_of = |text| t(&saying(&log, text)[0][..8]);
    let stood = time_of("1A01 departed from Park") - time_of("1A01 arrived at Park");
    // why: the log cuts each time to a whole second, so a 30 s stop can read as 31.
    assert!((30.0..=31.0).contains(&stood), "stood {stood} s");
}

#[test]
fn a_train_standing_next_to_it_is_coupled_on_and_dropped() {
    let waiting = vec![
        start("06:00", 1, 2),
        joined_by("06:00", "1B01"),
        remain_here(),
    ];
    let joining = vec![start("06:00", 3, 4), finish_join("06:00", "1A01")];
    let services = vec![service("1A01", waiting), service("1B01", joining)];
    let (s, log) = run_log(&bay(), services, 60.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    assert_eq!(train(&s, "1A01").mass_kg, 400_000.0);
    assert_eq!(train(&s, "1A01").power_w, 4_000_000.0);
    let run = s.state().runs.iter().find(|run| run.service == "1B01");
    assert_eq!(run.unwrap().status, RunStatus::Done);
    let told = "06:00:30: 1A01 joined by 1B01 at Bay";
    assert_eq!(saying(&log, "joined"), [told]);
}

#[test]
fn a_split_the_train_ran_past_is_a_missed_event() {
    let map = named_line("X-P-P-X", &[(&[2], "Ashfield"), (&[4], "Barton")]);
    let split_off = Action::FrontSplit(split("06:01", "2B01"));
    let services = vec![
        service(
            "1A01",
            vec![start("06:00", 0, 1), split_off, finish_exit("06:05", 6)],
        ),
        takeover(
            "2B01",
            vec![start_from_split("06:00", "1A01"), remain_here()],
        ),
    ];
    let (s, log) = run_log(&map, services, 3600.0);
    assert_eq!(s.state().counters.other_missed_events, 1.0);
    assert!(!saying(&log, "ERROR: 1A01 failed to split at").is_empty());
}

#[test]
fn a_split_train_has_its_length_back_once_joined_again() {
    let map = named_line("X-PPPPPP]", &[(&[2, 3, 4, 5, 6, 7], "Bay")]);
    let first = vec![
        start("06:00", 2, 3),
        off_front(),
        joined_by("06:02", "2B01"),
        remain_here(),
    ];
    let services = vec![
        service("1A01", first),
        takeover(
            "2B01",
            vec![
                start_from_split("06:00", "1A01"),
                finish_join("06:02", "1A01"),
            ],
        ),
    ];
    let (s, _) = run_log(&map, services, 180.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    assert_eq!(train(&s, "1A01").length_m, 200.0);
}

#[test]
fn coupling_keeps_the_slower_speed_the_reminder_and_both_lengths() {
    let map = named_line("X--PPPP]", &[(&[3, 4, 5, 6], "Bay")]);
    let waiting = vec![
        start("06:00", 3, 4),
        joined_by("06:00", "1B01"),
        remain_here(),
    ];
    let joining = vec![start("06:00", 5, 6), finish_join("06:00", "1A01")];
    let services = vec![service("1A01", waiting), service("1B01", joining)];
    let mut s = running_with(&map, services);
    s.advance(1.0);
    let partner = s.headed("1B01");
    s.train_mut(partner).signaller_max_speed = Some(50.0 / 3.6);
    s.handle(SimCommand::SetReminder {
        train_id: partner,
        reminder: Some("Rear portion".to_owned()),
    });
    s.advance(60.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    let lead = train(&s, "1A01");
    assert_eq!(lead.length_m, 400.0);
    assert!(close(lead.signaller_max_speed.unwrap(), 50.0 / 3.6));
    assert_eq!(lead.reminder.as_deref(), Some("Rear portion"));
}

/// `waiting` standing at `at` in Bay, and `joining` coming in from the left to it.
fn coming_to_join(joining: &str, at: (i32, i32)) -> Vec<Service> {
    let waits = vec![
        start("06:00", at.0, at.1),
        joined_by("06:00", joining),
        remain_here(),
    ];
    let comes = vec![
        start("06:00", 0, 1),
        arrive("Bay", "06:00"),
        finish_join("06:00", "1A01"),
    ];
    vec![service("1A01", waits), service(joining, comes)]
}

#[test]
fn a_train_coming_to_join_stops_behind_its_partner_and_couples() {
    let map = named_line("X--PPPP]", &[(&[3, 4, 5, 6], "Bay")]);
    let (s, log) = run_log(&map, coming_to_join("1B01", (5, 6)), 120.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    assert_eq!(saying(&log, "1A01 joined by 1B01 at Bay").len(), 1);
}

#[test]
fn a_train_coming_to_join_can_be_called_on_past_a_red_signal() {
    let map = named_line("X->-PPPP]", &[(&[4, 5, 6, 7], "Bay")]);
    let mut s = running_with(&map, coming_to_join("2B02", (6, 7)));
    s.advance(60.0);
    let view = s.view();
    let second = view.trains.iter().find(|t| t.headcode == "2B02").unwrap();
    assert_eq!(second.wait, Some(WaitReason::Signal));
    assert!(second.calling_on_allowed);

    let called = s.handle(SimCommand::CallOn { at: cell(2, 0) });
    assert_eq!(called, CommandResult::done());
    s.advance(150.0);
    assert_eq!(headcodes(&s), ["1A01"]);
    assert_eq!(s.state().counters.spads, 0.0);
    assert_eq!(s.state().counters.crashed_trains, 0.0);
    let log = s.log_texts();
    assert_eq!(saying(&log, "1A01 joined by 2B02 at Bay").len(), 1);
}

#[test]
fn a_split_is_held_by_points_against_it_until_they_are_thrown() {
    let mut map = passing_loop();
    for gx in [3, 4, 6] {
        let id = track_at(&map, gx, 0);
        map.set_platform1(id, true);
    }
    name_cells(&mut map, &[3, 4, 5, 6], 0, "Loop");
    let mut s = running_with(&map, splitting(3, 4, off_front()));
    let throw = SimCommand::TogglePoints { at: cell(5, 0) };
    assert_eq!(s.handle(throw.clone()), CommandResult::done());
    s.advance(45.0);
    assert_eq!(s.state().trains.len(), 1);
    let told = "06:00:30 WARNING: 1A01 unable to split - points set wrongly at Loop";
    assert_eq!(saying(&s.log_texts(), "unable to split"), [told]);

    assert_eq!(s.handle(throw), CommandResult::done());
    s.advance(30.0);
    assert_eq!(headcodes(&s), ["1A01", "2B01"]);
    let told = "1A01 split mass%-Power% = 50-50 from front to 2B01 at Loop";
    assert_eq!(saying(&s.log_texts(), told).len(), 1);
}

#[test]
fn a_train_overhanging_a_one_cell_platform_splits_one_cell_each_way() {
    let map = named_line("X--P---X", &[(&[3], "Halt")]);
    let (s, log) = run_log(&map, splitting(3, 4, off_front()), 60.0);
    assert_eq!(fronts(&s), (3, 5));
    assert_eq!(
        saying(&log, "2B01 created"),
        ["06:00:30: 2B01 created at Halt"]
    );
}

#[test]
fn a_split_with_little_room_ahead_uses_the_cells_behind() {
    // One named cell ahead and one behind, then none ahead and two behind.
    for (rear, front) in [(2, 3), (3, 4)] {
        let (s, _) = run_log(&bay(), splitting(rear, front, off_front()), 60.0);
        assert_eq!(fronts(&s), (2, 4));
    }
}

#[test]
fn the_stop_after_a_join_is_counted_from_the_later_arrival() {
    let map = named_line("X--PPPPPP--X", &[(&[3, 4, 5, 6, 7, 8], "Bay")]);
    let first = vec![
        start("06:00", 0, 1),
        arrive("Bay", "06:01"),
        joined_by("06:01", "1B01"),
        standing(300.0, depart("Bay", "06:01")),
        finish_exit("06:15", 11),
    ];
    let second = vec![
        start("06:03", 0, 1),
        arrive("Bay", "06:04"),
        finish_join("06:04", "1A01"),
    ];
    let services = vec![service("1A01", first), service("1B01", second)];
    let mut s = running_with(&map, services);
    s.advance(170.0);
    let arrived_at = |s: &Session, headcode| {
        find_train(s, headcode).and_then(|id| s.train(id).working.arrived_at)
    };
    let first = arrived_at(&s, "1A01").unwrap();
    let mut later = None;
    for _ in 0..300 {
        let joined =
            |run: &crate::types::ServiceRun| run.service == "1B01" && run.status == RunStatus::Done;
        if s.state().runs.iter().any(joined) {
            break;
        }
        s.advance(1.0);
        later = arrived_at(&s, "1B01").or(later);
    }
    let later = later.unwrap();
    assert!(later - first > 60.0);
    assert_eq!(s.state().trains.len(), 1);
    s.advance(1.0);
    let release_at = train(&s, "1A01").working.release_at.unwrap();
    assert!((release_at - (later + 300.0)).abs() < 5e-3);
}
