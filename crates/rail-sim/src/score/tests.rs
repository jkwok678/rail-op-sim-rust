use super::*;
use crate::types::Unreached;

const NONE: UnreachedLate = UnreachedLate {
    count: 0.0,
    late_mins: 0.0,
};
const HALF_PAST: SimTime = 23_400.0;

fn scored(percent: f64, rating: &str) -> Score {
    Score::Scored {
        percent,
        rating: rating.to_owned(),
    }
}

fn percent_with(c: &Counters, unreached: UnreachedLate, excess: f64) -> f64 {
    match overall_score(c, unreached, excess) {
        Score::Scored { percent, .. } => percent,
        Score::NotScored { .. } => panic!("no score"),
    }
}

fn percent_of(c: &Counters) -> f64 {
    percent_with(c, NONE, 0.0)
}

/// Written by Node 22 from random sessions. The first line names the columns.
const FROM_NODE: &str = include_str!("node-scores.txt");

#[test]
fn agrees_with_node() {
    let mut count = 0;
    for line in FROM_NODE.lines().skip(1) {
        let mut parts = line.splitn(31, ' ');
        let mut next = || parts.next().unwrap();
        let mut number = || next().parse::<f64>().unwrap();
        let counters = Counters {
            on_time_arrivals: number(),
            late_arrivals: number(),
            early_arrivals: number(),
            tot_late_arr_mins: number(),
            on_time_deps: number(),
            late_deps: number(),
            tot_late_dep_mins: number(),
            on_time_exits: number(),
            late_exits: number(),
            early_exits: number(),
            tot_late_exit_mins: number(),
            missed_stops: number(),
            other_missed_events: number(),
            skipped_events: number(),
            unexpected_exits: number(),
            incorrect_exits: number(),
            spads: number(),
            spad_risks: number(),
            derailments: number(),
            crashed_trains: number(),
            excess_lc_down_mins: number(),
            random_delay_mins: number(),
            train_failures: number(),
            ..Counters::default()
        };
        let unreached = Unreached {
            count: number(),
            booked_sum: number(),
        };
        let time = number();
        let crossings_down_since = match next() {
            "-" => Vec::new(),
            times => times.split(',').map(|t| t.parse().unwrap()).collect(),
        };
        let scoring = ScoringBasis {
            unreached,
            crossings_down_since,
            max_lateness: MaxLateness::default(),
        };
        let percent = next();
        let late_mins = next();
        let excess = next();
        let words = next();

        let found = performance_at(time, &counters, &scoring);
        match &found.score {
            Score::Scored { percent: p, rating } => {
                assert_eq!(p.to_string(), percent, "{line}");
                assert_eq!(rating, words, "{line}");
            }
            Score::NotScored { message } => {
                assert_eq!(("-", *message), (percent, words), "{line}");
            }
        }
        let bits = |x: f64| format!("{:016x}", x.to_bits());
        assert_eq!(bits(found.unreached.late_mins), late_mins, "{line}");
        assert_eq!(bits(found.excess_lc_down_mins), excess, "{line}");
        count += 1;
    }
    assert_eq!(count, 2000);
}

#[test]
fn is_perfect_with_nothing_late_or_missed() {
    let c = Counters {
        on_time_arrivals: 4.0,
        on_time_deps: 4.0,
        ..Counters::default()
    };
    assert_eq!(overall_score(&c, NONE, 0.0), scored(100.0, "Perfect!"));
}

#[test]
fn scores_late_arrivals_and_departures_by_their_average_over_all_events() {
    // 8 events, 10 minutes late: 100 * exp(-0.1732 * 10 / 8) = 80.5
    let c = Counters {
        on_time_arrivals: 2.0,
        late_arrivals: 2.0,
        tot_late_arr_mins: 6.0,
        on_time_deps: 3.0,
        late_deps: 1.0,
        tot_late_dep_mins: 4.0,
        ..Counters::default()
    };
    assert_eq!(overall_score(&c, NONE, 0.0), scored(80.0, "Good"));
}

#[test]
fn truncates_to_a_whole_percent_and_does_not_round() {
    // 100 * exp(-0.1732 * 3 / 10) = 94.9, which a round would call 95 and Excellent
    let c = Counters {
        on_time_arrivals: 9.0,
        late_arrivals: 1.0,
        tot_late_arr_mins: 3.0,
        ..Counters::default()
    };
    assert_eq!(overall_score(&c, NONE, 0.0), scored(94.0, "Very good"));
}

#[test]
fn drops_the_fraction_of_arrival_and_departure_minutes() {
    // 3.2 minutes late on one event: 3 gives 100 * exp(-0.5196) = 59.5 and 3.2 would give 57.5
    let c = Counters {
        late_arrivals: 1.0,
        tot_late_arr_mins: 3.2,
        ..Counters::default()
    };
    assert_eq!(percent_of(&c), 59.0);
}

#[test]
fn takes_random_delays_off_arrival_and_departure_lateness_and_nothing_else() {
    // 2 events, 10 - 6 = 4 minutes: 100 * exp(-0.1732 * 4 / 2) = 70.7
    for (random_delay_mins, percent) in [(6.9, 70.0), (30.0, 100.0)] {
        let c = Counters {
            late_arrivals: 1.0,
            tot_late_arr_mins: 2.0,
            late_deps: 1.0,
            tot_late_dep_mins: 8.0,
            random_delay_mins,
            ..Counters::default()
        };
        assert_eq!(percent_of(&c), percent);
    }
    let exits = Counters {
        late_exits: 1.0,
        tot_late_exit_mins: 15.0,
        random_delay_mins: 30.0,
        ..Counters::default()
    };
    assert_eq!(percent_of(&exits), 7.0);
}

#[test]
fn scores_missed_stops_spad_risks_and_incorrect_exits_as_a_share_of_events() {
    // 20 events, one missed stop: 100 * exp(-17.33 / 20) = 42.0
    let faults: [fn(&mut Counters); 3] = [
        |c| c.missed_stops = 1.0,
        |c| c.spad_risks = 1.0,
        |c| c.incorrect_exits = 1.0,
    ];
    for fault in faults {
        let mut c = Counters {
            on_time_arrivals: 10.0,
            on_time_deps: 10.0,
            ..Counters::default()
        };
        fault(&mut c);
        assert_eq!(percent_of(&c), 42.0);
    }
}

#[test]
fn charges_15_minutes_for_each_skipped_other_missed_and_unexpected_event() {
    // 10 events, 30 minutes: 100 * exp(-0.1732 * 30 / 10) = 59.5
    let base = Counters {
        on_time_arrivals: 5.0,
        on_time_deps: 5.0,
        ..Counters::default()
    };
    let faults: [fn(&mut Counters); 3] = [
        |c| c.skipped_events = 2.0,
        |c| c.other_missed_events = 2.0,
        |c| c.unexpected_exits = 2.0,
    ];
    for fault in faults {
        let mut c = base.clone();
        fault(&mut c);
        assert_eq!(percent_of(&c), 59.0);
    }
    assert_eq!(percent_with(&base, NONE, 2.0), 59.0);
}

#[test]
fn counts_unreached_locations_as_events_and_their_lateness_as_minutes() {
    // 2 events, 10 minutes: 100 * exp(-0.1732 * 10 / 2) = 42.0
    let c = Counters {
        on_time_arrivals: 1.0,
        ..Counters::default()
    };
    let unreached = UnreachedLate {
        count: 1.0,
        late_mins: 10.0,
    };
    assert_eq!(percent_with(&c, unreached, 0.0), 42.0);
}

#[test]
fn leaves_passes_out() {
    let c = Counters {
        late_passes: 4.0,
        tot_late_pass_mins: 40.0,
        ..Counters::default()
    };
    let message = NO_SCORE_MESSAGE;
    assert_eq!(overall_score(&c, NONE, 0.0), Score::NotScored { message });
}

#[test]
fn combines_every_part() {
    let c = Counters {
        on_time_arrivals: 3.0,
        late_arrivals: 1.0,
        tot_late_arr_mins: 4.0,
        on_time_deps: 3.0,
        late_deps: 1.0,
        tot_late_dep_mins: 2.0,
        on_time_exits: 1.0,
        late_exits: 1.0,
        tot_late_exit_mins: 5.0,
        other_missed_events: 1.0,
        skipped_events: 1.0,
        missed_stops: 1.0,
        spad_risks: 1.0,
        ..Counters::default()
    };
    // events 12; late 6 + 7 + 5 + 15 * (1 + 1 + 0.4) = 54; faults 2
    // 100 * exp(-0.1732 * 54 / 12) * exp(-17.33 * 2 / 12) = 2.55
    let unreached = UnreachedLate {
        count: 2.0,
        late_mins: 7.0,
    };
    assert_eq!(overall_score(&c, unreached, 0.4), scored(2.0, "Abysmal"));
}

#[test]
fn gives_5_for_a_spad_or_a_derailment_and_0_for_a_crash() {
    let disastrous = scored(5.0, "Disastrous - potential loss of life");
    for (events, spads, derailments) in [(4.0, 1.0, 0.0), (4.0, 0.0, 1.0), (0.0, 1.0, 0.0)] {
        let mut c = Counters {
            on_time_arrivals: events,
            on_time_deps: events,
            spads,
            derailments,
            ..Counters::default()
        };
        assert_eq!(overall_score(&c, NONE, 0.0), disastrous);
        c.crashed_trains = 2.0;
        assert_eq!(
            overall_score(&c, NONE, 0.0),
            scored(0.0, "Catastrophic - loss of life")
        );
    }
}

#[test]
fn gives_no_score_without_events() {
    let Score::NotScored { message } = overall_score(&Counters::default(), NONE, 0.0) else {
        panic!("scored");
    };
    assert_eq!(
        message,
        "There were no timetabled departures, arrivals or exits so there is insufficient information to provide a performance score or rating"
    );
}

#[test]
fn rates_dire_from_5_to_9_and_abysmal_below() {
    for (tot_late_arr_mins, percent, rating) in [(15.0, 7.0, "Dire"), (20.0, 3.0, "Abysmal")] {
        let c = Counters {
            late_arrivals: 1.0,
            tot_late_arr_mins,
            ..Counters::default()
        };
        assert_eq!(overall_score(&c, NONE, 0.0), scored(percent, rating));
    }
}

#[test]
fn names_each_band_from_its_lowest_percent() {
    for (lowest, highest, rating) in [
        (100.0, 100.0, "Perfect!"),
        (95.0, 99.0, "Excellent"),
        (90.0, 94.0, "Very good"),
        (80.0, 89.0, "Good"),
        (70.0, 79.0, "Fair"),
        (60.0, 69.0, "Unacceptable"),
        (50.0, 59.0, "Poor"),
        (40.0, 49.0, "Bad"),
        (30.0, 39.0, "Very bad"),
        (20.0, 29.0, "Terrible"),
        (10.0, 19.0, "Appalling"),
        (5.0, 9.0, "Dire"),
        (0.0, 4.0, "Abysmal"),
    ] {
        assert_eq!(rating_for(lowest, false, false, 0.0), rating);
        assert_eq!(rating_for(highest, false, false, 0.0), rating);
    }
}

#[test]
fn excuses_a_poor_rating_when_trains_have_failed() {
    let one = ", though the failure would account for some poor performance";
    for (percent, rating) in [
        (69.0, "Unacceptable"),
        (50.0, "Poor"),
        (40.0, "Bad"),
        (30.0, "Very bad"),
        (20.0, "Terrible"),
        (10.0, "Appalling"),
        (5.0, "Dire"),
    ] {
        assert_eq!(
            rating_for(percent, false, false, 1.0),
            format!("{rating}{one}")
        );
    }
    assert_eq!(
        rating_for(50.0, false, false, 2.0),
        "Poor, though the failures would account for some poor performance"
    );
    assert_eq!(rating_for(70.0, false, false, 1.0), "Fair");
    assert_eq!(rating_for(4.0, false, false, 1.0), "Abysmal");
    assert_eq!(
        rating_for(5.0, true, false, 1.0),
        "Disastrous - potential loss of life"
    );
    assert_eq!(
        rating_for(0.0, false, true, 1.0),
        "Catastrophic - loss of life"
    );
}

fn unreached(count: f64, booked_sum: f64) -> ScoringBasis {
    ScoringBasis {
        unreached: Unreached { count, booked_sum },
        ..ScoringBasis::default()
    }
}

#[test]
fn turns_the_booked_times_of_unreached_arrivals_into_minutes_late_now() {
    // booked 06:15 and 06:25, now 06:30: 15 and 5 minutes late
    let scoring = unreached(2.0, 22_500.0 + 23_100.0);
    let found = performance_at(HALF_PAST, &Counters::default(), &scoring);
    let expected = UnreachedLate {
        count: 2.0,
        late_mins: 20.0,
    };
    assert_eq!(found.unreached, expected);
}

#[test]
fn charges_a_crossing_still_down_for_the_time_past_three_minutes() {
    let down = |counted: f64, ago: &[f64]| {
        let counters = Counters {
            excess_lc_down_mins: counted,
            ..Counters::default()
        };
        let scoring = ScoringBasis {
            crossings_down_since: ago.iter().map(|s| HALF_PAST - s).collect(),
            ..ScoringBasis::default()
        };
        performance_at(HALF_PAST, &counters, &scoring).excess_lc_down_mins
    };
    assert_eq!(down(0.0, &[180.0]), 0.0);
    assert_eq!(down(0.0, &[300.0]), 2.0);
    // why: two crossings add, each with its own allowance.
    assert_eq!(down(0.0, &[300.0, 420.0]), 6.0);
    assert_eq!(down(1.5, &[300.0]), 3.5);
}

#[test]
fn drops_excess_of_a_tenth_of_a_minute_or_less() {
    // 0.2 minutes is 3 minutes late on one event, which is 59
    for (counted, kept, percent) in [(0.05, 0.0, 100.0), (0.2, f64::from(0.2_f32), 59.0)] {
        let c = Counters {
            on_time_arrivals: 1.0,
            excess_lc_down_mins: counted,
            ..Counters::default()
        };
        let found = performance_at(HALF_PAST, &c, &ScoringBasis::default());
        assert_eq!(found.excess_lc_down_mins, kept);
        assert_eq!(percent_with(&c, NONE, kept), percent);
    }
}

#[test]
fn scores_a_session_stopped_early_with_a_late_train_that_never_arrived() {
    // one on-time arrival and one booked 06:00 not reached by 06:30: 30 minutes over 2 events
    let c = Counters {
        on_time_arrivals: 1.0,
        ..Counters::default()
    };
    // 100 * exp(-0.1732 * 30 / 2) = 7.4
    let found = performance_at(HALF_PAST, &c, &unreached(1.0, 21_600.0));
    assert_eq!(found.score, scored(7.0, "Dire"));
}
