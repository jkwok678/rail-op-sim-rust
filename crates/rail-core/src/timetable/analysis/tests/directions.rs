use super::*;

const TIME: &str = "08:00";

/// why: Alpha, Beta and Gamma in a row, with an exit at the left and buffers at the right.
fn railway() -> RailMap {
    line("X-PP-PP-PP]", &[(2, "Alpha"), (5, "Beta"), (8, "Gamma")])
}

fn create(rear: i32, front: i32) -> Value {
    enters(TIME, rear, front)
}

fn enter() -> Value {
    create(0, 1)
}

fn turn() -> Value {
    timed("changeDirection", TIME)
}

fn leave() -> Value {
    exits(TIME, 0)
}

fn call(location: &str) -> Value {
    calls(location, TIME, TIME)
}

fn pass(location: &str) -> Value {
    passes(location, TIME)
}

fn next(reference: &str) -> Value {
    linked("finishNewService", TIME, "nextRef", reference)
}

fn from(reference: &str) -> Value {
    linked("startNewService", TIME, "fromRef", reference)
}

fn findings_on(map: &RailMap, services: &[Value]) -> Vec<String> {
    check_directions(&timetable(services), map)
        .iter()
        .map(|found| {
            let check = match found.check {
                DirectionCheck::StartsFacingBuffers => "startsFacingBuffers",
                DirectionCheck::ChangeMayBeMissing => "changeMayBeMissing",
                DirectionCheck::ChangeMayBeUnneeded => "changeMayBeUnneeded",
            };
            let location = found.location.as_deref().unwrap_or("null");
            format!(
                "{check} {}[{}] {location}",
                found.reference, found.action_index
            )
        })
        .collect()
}

fn findings(services: &[Value]) -> Vec<String> {
    findings_on(&railway(), services)
}

fn one(actions: &[Value]) -> Vec<String> {
    findings(&[service("1A01", actions)])
}

fn none() -> [&'static str; 0] {
    []
}

#[test]
fn reports_a_start_facing_buffers_unless_the_train_turns_next() {
    let into_buffers = create(8, 9);
    let report = "startsFacingBuffers 1A01[0] Gamma";
    assert_eq!(one(&[into_buffers.clone(), stays()]), [report]);
    let turned = one(&[into_buffers, turn(), call("Beta"), stays()]);
    assert!(!turned.contains(&report.to_owned()));
    assert_eq!(one(&[create(9, 8), stays()]), none());
}

#[test]
fn leaves_out_a_train_the_signaller_drives() {
    let mut start = create(8, 9);
    start["signallerControl"] = json!(true);
    assert_eq!(one(&[start]), none());
}

#[test]
fn reports_the_return_unless_the_train_turns_on_the_way() {
    let there = [enter(), call("Alpha"), call("Beta")];
    let back = [&there[..], &[pass("Alpha"), leave()]].concat();
    assert_eq!(one(&back), ["changeMayBeMissing 1A01[3] Alpha"]);
    let turned = [&there[..], &[turn(), pass("Alpha"), leave()]].concat();
    assert_eq!(one(&turned), none());
}

#[test]
fn allows_two_entries_in_a_row_at_one_place() {
    assert_eq!(
        one(&[enter(), call("Alpha"), call("Alpha"), stays()]),
        none()
    );
}

#[test]
fn counts_the_place_where_the_last_change_of_direction_was_made() {
    let actions = [
        enter(),
        call("Alpha"),
        call("Beta"),
        turn(),
        call("Alpha"),
        call("Beta"),
        stays(),
    ];
    assert_eq!(one(&actions), ["changeMayBeMissing 1A01[5] Beta"]);
}

#[test]
fn counts_a_named_exit_the_train_comes_and_goes_by() {
    let mut map = railway();
    name_cells(&mut map, &[0], "Westbound", 0);
    let straight = service("1A01", &[enter(), call("Alpha"), leave()]);
    assert_eq!(
        findings_on(&map, &[straight]),
        ["changeMayBeMissing 1A01[2] Westbound"]
    );
    let turned = service("1A01", &[enter(), call("Alpha"), turn(), leave()]);
    assert_eq!(findings_on(&map, &[turned]), none());
}

#[test]
fn follows_the_train_into_its_next_service() {
    let out = service(
        "1A01",
        &[enter(), call("Alpha"), call("Beta"), next("1A02")],
    );
    let back = service("1A02", &[from("1A01"), call("Alpha"), leave()]);
    assert_eq!(
        findings(&[back, out.clone()]),
        ["changeMayBeMissing 1A02[1] Alpha"]
    );
    let turned = service("1A02", &[from("1A01"), turn(), call("Alpha"), leave()]);
    assert_eq!(findings(&[turned, out]), none());
}

#[test]
fn follows_both_trains_after_a_split_and_reports_what_they_share_once() {
    let whole = |after: &[Value]| {
        let split = linked("rearSplit", TIME, "newRef", "2A01");
        let before = [enter(), call("Alpha"), call("Beta"), split];
        service("1A01", &[&before[..], after].concat())
    };
    let portion = |actions: &[Value]| {
        let start = linked("startFromSplit", TIME, "fromRef", "1A01");
        service("2A01", &[&[start][..], actions].concat())
    };
    assert_eq!(
        findings(&[
            whole(&[call("Alpha"), stays()]),
            portion(&[turn(), call("Alpha"), stays()]),
        ]),
        ["changeMayBeMissing 1A01[4] Alpha"]
    );
    assert_eq!(
        findings(&[
            whole(&[turn(), call("Alpha"), stays()]),
            portion(&[call("Alpha"), stays()]),
        ]),
        ["changeMayBeMissing 2A01[1] Alpha"]
    );
    let shared = service(
        "1A01",
        &[
            enter(),
            call("Alpha"),
            call("Beta"),
            call("Alpha"),
            linked("rearSplit", TIME, "newRef", "2A01"),
            stays(),
        ],
    );
    assert_eq!(
        findings(&[shared, portion(&[stays()])]),
        ["changeMayBeMissing 1A01[3] Alpha"]
    );
}

#[test]
fn follows_a_train_into_a_shuttle_and_on_to_the_service_that_ends_it() {
    let mut start = linked("startShuttle", TIME, "fromRef", "1A01");
    start["otherRef"] = json!("2S01");
    let mut finish = linked("finishShuttleNewService", TIME, "nextRef", "1A02");
    finish["otherRef"] = json!("2S01");
    let found = findings(&[
        service(
            "1A01",
            &[
                enter(),
                call("Alpha"),
                linked("finishToShuttle", TIME, "nextRef", "2S01"),
            ],
        ),
        service("2S01", &[start, call("Beta"), finish]),
        service(
            "1A02",
            &[
                linked("startFromShuttle", TIME, "fromRef", "2S01"),
                call("Alpha"),
                leave(),
            ],
        ),
    ]);
    assert_eq!(found, ["changeMayBeMissing 1A02[1] Alpha"]);
}

#[test]
fn stops_when_services_lead_back_to_each_other() {
    let found = findings(&[
        service("1A01", &[enter(), call("Alpha"), next("1A02")]),
        service("1A02", &[from("1A01"), call("Beta"), next("1A01")]),
    ]);
    assert_eq!(found, none());
}

#[test]
fn reports_a_change_when_no_place_is_on_both_sides() {
    let actions = [
        enter(),
        call("Alpha"),
        call("Beta"),
        turn(),
        call("Gamma"),
        stays(),
    ];
    assert_eq!(one(&actions), ["changeMayBeUnneeded 1A01[3] Beta"]);
}

#[test]
fn does_not_count_the_place_where_the_change_happens() {
    assert_eq!(
        one(&[enter(), call("Beta"), turn(), call("Beta"), leave()]),
        ["changeMayBeUnneeded 1A01[2] Beta"]
    );
}

#[test]
fn counts_an_exit_named_like_the_station_the_train_stands_at() {
    let mut map = railway();
    name_cells(&mut map, &[0], "Alpha", 0);
    let turned = service("1A01", &[enter(), call("Alpha"), turn(), leave()]);
    assert_eq!(findings_on(&map, &[turned]), none());
}

#[test]
fn looks_no_further_than_the_changes_on_either_side() {
    let actions = [
        enter(),
        call("Alpha"),
        call("Beta"),
        turn(),
        call("Gamma"),
        turn(),
        call("Alpha"),
        stays(),
    ];
    assert_eq!(
        one(&actions),
        [
            "changeMayBeUnneeded 1A01[3] Beta",
            "changeMayBeUnneeded 1A01[5] Gamma",
        ]
    );
}
