use super::*;

/// why: one way in at each end, and only the east one has a name.
fn railway() -> RailMap {
    let mut map = line("X-P-P-P-X", &[(2, "Alpha"), (4, "Beta"), (6, "Gamma")]);
    name_cells(&mut map, &[8], "East", 0);
    map
}

const ALPHA: i32 = 2;
const BETA: i32 = 4;
const GAMMA: i32 = 6;

fn comes_in(reference: &str, start: &str, time: &str, rear: i32) -> Value {
    train(
        reference,
        &[enters(start, rear, rear), arrives("Beta", time), stays()],
    )
}

fn texts(check: &ClashCheck) -> Vec<String> {
    check
        .rows
        .iter()
        .map(|row| {
            let trains: Vec<String> = row
                .trains
                .iter()
                .map(|train| {
                    let run = match train.run {
                        0 => String::new(),
                        run => format!(" {run}"),
                    };
                    let (reference, letter) = (&train.reference, &train.letter);
                    format!("{reference}{run} {} {letter}", clock(train.time))
                })
                .collect();
            let star = if row.full { "* " } else { "" };
            format!("{star}{}: {}", row.location, trains.join(", "))
        })
        .collect()
}

fn check(
    services: &[Value],
    arrivals: u32,
    departures: u32,
    map: &RailMap,
) -> (Vec<String>, Vec<String>) {
    let within = ClashRanges {
        arrivals,
        departures,
    };
    let found = analyse_timetable(&timetable(services), map, within);
    (texts(&found.arrivals), texts(&found.departures))
}

#[test]
fn measures_from_the_first_of_a_group_and_starts_the_next_from_its_last() {
    let services = [
        comes_in("1A01", "09:00", "10:00", 0),
        comes_in("1A02", "09:10", "10:03", 0),
        comes_in("1A03", "09:20", "10:06", 0),
        comes_in("1A04", "09:30", "10:10", 0),
    ];
    assert_eq!(
        check(&services, 3, 0, &railway()).0,
        [
            "* Beta: 1A01 10:00 A, 1A02 10:03 A",
            "* Beta: 1A02 10:03 A, 1A03 10:06 A",
        ]
    );
    assert!(check(&services, 2, 0, &railway()).0.is_empty());
}

#[test]
fn compares_whole_minutes_and_has_its_own_range_for_departures() {
    let services = [
        train(
            "1A01",
            &[enters("09:00", 0, 0), passes("Beta", "10:00:50"), stays()],
        ),
        train(
            "1A02",
            &[enters("09:10", 0, 0), passes("Beta", "10:01:10"), stays()],
        ),
    ];
    let (arrivals, departures) = check(&services, 0, 0, &railway());
    assert!(arrivals.is_empty() && departures.is_empty());
    let (arrivals, departures) = check(&services, 0, 1, &railway());
    assert!(arrivals.is_empty());
    assert_eq!(departures, ["* Beta: 1A01 10:00 A, 1A02 10:01 B"]);
}

#[test]
fn counts_entering_as_a_departure_and_leaving_as_an_arrival_with_or_without_a_name() {
    let services = ["1A01", "1A02"]
        .map(|reference| train(reference, &[enters("09:00", 0, 0), exits("09:30", 8)]));
    let (arrivals, departures) = check(&services, 0, 0, &railway());
    assert_eq!(arrivals, ["* East: 1A01 09:30 A, 1A02 09:30 A"]);
    assert_eq!(departures, ["* (0, 0): 1A01 09:00 A, 1A02 09:00 A"]);
}

#[test]
fn does_not_count_a_train_that_takes_over_or_is_there_from_the_start() {
    let services = [
        train(
            "1A01",
            &[
                enters("09:00", 0, 0),
                arrives("Beta", "09:30"),
                linked("finishNewService", "10:00", "nextRef", "2B01"),
            ],
        ),
        service(
            "2B01",
            &[
                linked("startNewService", "10:00", "fromRef", "1A01"),
                departs("Beta", "10:05"),
                exits("10:20", 8),
            ],
        ),
        train(
            "3C01",
            &[
                enters("10:00", 0, 0),
                departs("Beta", "10:10"),
                exits("10:30", 8),
            ],
        ),
        comes_in("4D01", "09:40", "10:00", 0),
    ];
    let (arrivals, departures) = check(&services, 0, 0, &railway());
    assert!(arrivals.is_empty() && departures.is_empty());
}

#[test]
fn does_not_set_a_train_against_itself_but_does_set_two_of_its_runs() {
    let once = train(
        "1A01",
        &[
            enters("09:00", 0, 0),
            passes("East", "09:29"),
            exits("09:30", 8),
        ],
    );
    assert!(
        check(std::slice::from_ref(&once), 5, 0, &railway())
            .0
            .is_empty()
    );
    assert_eq!(
        check(&[repeated(once, 5)], 5, 0, &railway()).0,
        ["* East: 1A01 09:29 A, 1A01 1 09:34 A"]
    );
}

fn two_platforms() -> RailMap {
    let mut map = line("X-P-P-X", &[]);
    name_cells(&mut map, &[2, 4], "Beta", 0);
    map
}

#[test]
fn gives_each_direction_its_own_letter_and_stars_a_letter_that_fills_the_platforms() {
    let mut services = vec![
        comes_in("1A01", "09:00", "10:00", 0),
        comes_in("2B01", "09:00", "10:00", GAMMA),
    ];
    assert_eq!(
        check(&services, 0, 0, &two_platforms()).0,
        ["Beta: 1A01 10:00 A, 2B01 10:00 B"]
    );
    services.push(comes_in("3C01", "09:05", "10:00", 0));
    assert_eq!(
        check(&services, 0, 0, &two_platforms()).0,
        ["* Beta: 1A01 10:00 A, 2B01 10:00 B, 3C01 10:00 A"]
    );
}

#[test]
fn looks_no_further_than_a_change_of_direction() {
    let shunter = train(
        "1A01",
        &[
            enters("08:00", 0, 0),
            arrives("Gamma", "08:30"),
            timed("changeDirection", "08:40"),
            departs("Gamma", "08:50"),
            arrives("Beta", "10:00"),
            timed("changeDirection", "10:03"),
            departs("Beta", "10:05"),
            exits("10:20", 8),
        ],
    );
    let through = train(
        "2B01",
        &[
            enters("09:00", 0, 0),
            arrives("Beta", "10:00"),
            departs("Beta", "10:05"),
            passes("Gamma", "10:10"),
            exits("10:15", 8),
        ],
    );
    let (arrivals, departures) = check(&[shunter, through], 0, 0, &railway());
    assert_eq!(arrivals, ["* Beta: 1A01 10:00 A, 2B01 10:00 B"]);
    assert_eq!(departures, ["* Beta: 1A01 10:05 A, 2B01 10:05 A"]);
}

#[test]
fn does_not_pass_a_letter_on_and_gives_a_shared_train_the_later_letter() {
    let services = [
        train(
            "1A01",
            &[enters("08:00", ALPHA, ALPHA), exits("10:00", GAMMA)],
        ),
        train(
            "1A02",
            &[enters("08:01", BETA, BETA), exits("10:00", GAMMA)],
        ),
        train(
            "1A03",
            &[
                enters("08:02", ALPHA, ALPHA),
                passes("Beta", "09:00"),
                exits("10:00", GAMMA),
            ],
        ),
    ];
    assert_eq!(
        check(&services, 0, 0, &railway()).0,
        ["* Gamma: 1A01 10:00 A, 1A02 10:00 B, 1A03 10:00 B"]
    );
}

#[test]
fn goes_on_to_aa_after_z() {
    let services: Vec<Value> = (0..27)
        .map(|i| comes_in(&format!("{}", 100 + i), "09:00", "10:00", 20 + i))
        .collect();
    let rows = check(&services, 0, 0, &railway()).0;
    assert!(rows[0].contains("125 10:00 Z, 126 10:00 AA"));
}

fn file_lines(written: &Timetable, arrivals: u32) -> Vec<String> {
    let within = ClashRanges {
        arrivals,
        departures: 0,
    };
    let analysis = analyse_timetable(written, &railway(), within);
    let file = timetable_analysis_file(&analysis, written);
    file.split("\r\n").map(str::to_owned).collect()
}

#[test]
fn the_analysis_file_has_a_block_for_each_check_in_railoss_order_and_columns() {
    let services = [
        repeated(comes_in("1A01", "09:00", "10:00", 0), 1),
        comes_in("2B01", "09:20", "10:01", 0),
    ];
    let mut written = timetable(&services);
    written.title = Some("Sunday".to_owned());
    let lines = file_lines(&written, 1);
    assert_eq!(
        lines[..11],
        [
            "\u{feff}Timetable analysis for timetable: 'Sunday'",
            "",
            "",
            "Arrival & pass analysis: an asterisk means that the number of same approach code arrivals and passes is equal to or greater than the number of platforms.",
            "If the total number of arrivals and passes at the same time exceeds the number of platforms the 'Trains present at location analysis' will show an asterisk.",
            "",
            "Location,Number of,Number of,Services arriving within 1 minute with their arrival times and approach codes",
            ",Platforms,Trains",
            "",
            "* Beta,1,3,1A01 (First service),10:00,A,1A01 (Repeat 1),10:01,A,2B01,10:01,A",
            "",
        ]
    );
    for line in [
        "Nothing to report for departures",
        "* Beta,1,3,10:01 (3 remain here),1A01 (First service),1A01 (Repeat 1),2B01",
    ] {
        assert!(lines.iter().any(|found| found == line), "{line}");
    }
}

#[test]
fn the_analysis_file_says_so_where_a_check_finds_nothing() {
    let mut lines = file_lines(&timetable(&[]), 0);
    lines.retain(|line| line.starts_with("Nothing"));
    assert_eq!(
        lines,
        [
            "Nothing to report for arrivals",
            "Nothing to report for departures",
            "Nothing to report for trains at locations",
            "Nothing to report for train facing directions",
            "Nothing to report for missing changes of direction",
            "Nothing to report for questionable changes of direction",
        ]
    );
}

#[test]
fn the_analysis_file_lists_each_direction_finding_with_its_service_time_and_place() {
    let astray = train(
        "1A01",
        &[
            enters("09:00", 0, 0),
            passes("Alpha", "09:10"),
            passes("Beta", "09:20"),
            passes("Alpha", "09:30"),
            exits("09:40", 8),
        ],
    );
    let lines = file_lines(&timetable(&[astray]), 0);
    let from = lines
        .iter()
        .position(|line| line.starts_with("Possibly missing"))
        .unwrap();
    assert_eq!(
        lines[from + 2..from + 6],
        ["", "Service,Time,Location", "", "1A01,09:30,Alpha"]
    );
}
