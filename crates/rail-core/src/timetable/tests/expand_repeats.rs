use std::collections::BTreeSet;

use super::*;

fn repeat() -> Value {
    json!({ "intervalMinutes": 20, "headcodeIncrement": 2, "count": 3 })
}

fn start(time: &str, rear: i32, front: i32) -> Value {
    json!({ "kind": "startNew", "time": t(time),
        "rear": { "gx": rear, "gy": 0 }, "front": { "gx": front, "gy": 0 } })
}

fn turn(time: &str) -> Value {
    json!({ "kind": "changeDirection", "time": t(time) })
}

fn leave(time: &str) -> Value {
    json!({ "kind": "finishExit", "time": t(time), "exits": [{ "gx": 0, "gy": 0 }] })
}

fn repeating(reference: &str, actions: Value) -> Service {
    service(json!({ "ref": reference, "repeat": repeat(), "actions": actions }))
}

fn with_train(service: Service) -> Service {
    Service {
        train: Some(create_default_train_spec()),
        ..service
    }
}

fn plain() -> Service {
    Service {
        description: Some("Ashfield to Barton".to_owned()),
        ..with_train(repeating(
            "1A00",
            json!([
                start("06:00", 0, 1),
                { "kind": "stop", "location": "Ashfield", "arrive": t("06:01"),
                  "depart": t("06:02"), "minDwellSeconds": 40 },
                { "kind": "pass", "time": t("06:03"), "location": "Barton", "warning": true },
                leave("06:05"),
            ]),
        ))
    }
}

fn split(kind: &str) -> Vec<Service> {
    vec![
        with_train(repeating(
            "1A00",
            json!([
                start("06:00", 1, 2),
                { "kind": kind, "time": t("06:01"), "newRef": "2B01",
                  "massPercent": 30, "powerPercent": 40, "warning": true },
                leave("06:08"),
            ]),
        )),
        repeating(
            "2B01",
            json!([{ "kind": "startFromSplit", "time": t("06:01"), "fromRef": "1A00" }, leave("06:08")]),
        ),
    ]
}

fn join() -> Vec<Service> {
    vec![
        with_train(repeating(
            "1A00",
            json!([start("06:00", 1, 2),
                { "kind": "joinedBy", "time": t("06:01"), "otherRef": "2B01" }, leave("06:05")]),
        )),
        with_train(repeating(
            "2B01",
            json!([start("06:00", 3, 4),
                { "kind": "finishJoin", "time": t("06:01"), "otherRef": "1A00" }]),
        )),
    ]
}

fn chain() -> [Service; 3] {
    [
        repeating(
            "2B01",
            json!([
                { "kind": "startNewService", "time": t("06:04"), "fromRef": "1A00" },
                turn("06:04"),
                { "kind": "finishNewService", "time": t("06:05"), "nextRef": "5C00" },
            ]),
        ),
        with_train(repeating(
            "1A00",
            json!([
                start("06:00", 0, 1),
                { "kind": "stop", "location": "Bay", "arrive": t("06:01") },
                { "kind": "finishNewService", "time": t("06:04"), "nextRef": "2B01" },
            ]),
        )),
        repeating(
            "5C00",
            json!([
                { "kind": "startNewService", "time": t("06:05"), "fromRef": "2B01" },
                { "kind": "changeDescription", "time": t("06:05"), "description": "Empty" },
                leave("06:07"),
            ]),
        ),
    ]
}

fn outward(first: Value) -> Service {
    repeating(
        "1A00",
        json!([
            first,
            { "kind": "stop", "location": "Ashfield", "depart": t("06:02") },
            { "kind": "stop", "location": "Barton", "arrive": t("06:04") },
            { "kind": "finishNewService", "time": t("06:06"), "nextRef": "1A01" },
        ]),
    )
}

fn inward(last: Value) -> Service {
    repeating(
        "1A01",
        json!([
            { "kind": "startNewService", "time": t("06:06"), "fromRef": "1A00" },
            turn("06:07"),
            { "kind": "stop", "location": "Barton", "depart": t("06:08") },
            { "kind": "stop", "location": "Ashfield", "arrive": t("06:10") },
            turn("06:15"),
            last,
        ]),
    )
}

fn created(other: &str) -> Value {
    let mut first = start("06:00", 1, 2);
    first["kind"] = json!("startNewShuttle");
    first["otherRef"] = json!(other);
    first
}

fn fed() -> Value {
    json!({ "kind": "startShuttle", "time": t("06:00"), "fromRef": "5X00", "otherRef": "1A01" })
}

fn stays_here(time: &str) -> Value {
    json!({ "kind": "finishShuttleRemainHere", "time": t(time), "otherRef": "1A00", "warning": true })
}

fn hands_over() -> Value {
    json!({ "kind": "finishShuttleNewService", "time": t("06:20"), "otherRef": "1A00", "nextRef": "5Y00" })
}

fn feeder() -> Service {
    service(json!({ "ref": "5X00", "train": train(), "actions": [
        start("05:55", 1, 2),
        { "kind": "finishToShuttle", "time": t("06:00"), "nextRef": "1A00" },
    ] }))
}

fn finisher() -> Service {
    service(json!({ "ref": "5Y00", "actions": [
        { "kind": "startFromShuttle", "time": t("07:20"), "fromRef": "1A01" },
        { "kind": "stop", "location": "Ashfield", "depart": t("07:22") },
        { "kind": "finishRemainHere" },
    ] }))
}

fn fed_shuttle() -> Timetable {
    timetable(vec![
        feeder(),
        outward(fed()),
        inward(hands_over()),
        finisher(),
    ])
}

fn find<'a>(timetable: &'a Timetable, reference: &str) -> &'a Service {
    let mut services = timetable.services.iter();
    services.find(|s| s.reference == reference).unwrap()
}

#[test]
fn leaves_nothing_repeating() {
    for (services, count) in [
        (vec![plain()], 4),
        (split("frontSplit"), 8),
        (split("rearSplit"), 8),
        (join(), 8),
        (chain().to_vec(), 12),
        (
            vec![
                inward(hands_over()),
                finisher(),
                with_train(outward(created("1A01"))),
            ],
            9,
        ),
        (fed_shuttle().services, 10),
    ] {
        let before = timetable(services);
        assert_eq!(structure_codes(&before), [""; 0]);
        let after = expand_repeats(&before, "1A00").unwrap();
        assert_eq!(structure_codes(&after), [""; 0]);
        assert_eq!(after.services.len(), count);
        assert!(after.services.iter().all(|s| s.repeat.is_none()));
        assert!(
            !after
                .services
                .iter()
                .flat_map(|s| &s.actions)
                .any(is_shuttle_action)
        );
        for working in workings_of(&after) {
            for (event, linked) in working
                .events
                .iter()
                .filter_map(|e| Some((e, e.linked.as_ref()?)))
            {
                let other = find(&after, linked.reference);
                assert!(other.actions.iter().any(|a| action_time(a) == event.time));
            }
        }
    }
}

#[test]
fn keeps_what_a_split_does() {
    for kind in ["frontSplit", "rearSplit"] {
        let after = expand_repeats(&timetable(split(kind)), "2B01").unwrap();
        assert_eq!(
            find(&after, "1A04").actions[1],
            action(json!({ "kind": kind, "time": t("06:41"), "newRef": "2B05",
                "massPercent": 30, "powerPercent": 40, "warning": true }))
        );
    }
}

#[test]
fn puts_each_run_where_its_service_stood() {
    let other = service(json!({ "ref": "9Z99", "actions": [start("09:00", 1, 2)] }));
    let [second, first, third] = chain();
    let before = timetable(vec![second, other.clone(), first, third]);
    let after = expand_repeats(&before, "5C00").unwrap();
    assert_eq!(
        refs(&after),
        [
            "2B01", "2B03", "2B05", "2B07", "9Z99", "1A00", "1A02", "1A04", "1A06", "5C00", "5C02",
            "5C04", "5C06",
        ]
    );
    assert_eq!(after.services[4], other);
    assert_eq!(
        find(&after, "2B05"),
        &service(json!({ "ref": "2B05", "actions": [
            { "kind": "startNewService", "time": t("06:44"), "fromRef": "1A04" },
            turn("06:44"),
            { "kind": "finishNewService", "time": t("06:45"), "nextRef": "5C04" },
        ] }))
    );
}

#[test]
fn keeps_each_heading_above_the_services_it_was_above() {
    let comment = |text: &str, above| TimetableComment {
        text: text.to_owned(),
        above,
    };
    let before = Timetable {
        comments: vec![comment("First", 0), comment("Second", 1)],
        ..timetable(vec![
            plain(),
            service(json!({ "ref": "9Z99", "actions": [] })),
        ])
    };
    let after = expand_repeats(&before, "1A00").unwrap();
    assert_eq!(after.comments, [comment("First", 0), comment("Second", 4)]);
    assert_eq!(refs(&after).last(), Some(&"9Z99"));
}

#[test]
fn keeps_the_description_and_dwell_and_the_train_only_where_one_is_created() {
    let after = expand_repeats(&timetable(vec![plain()]), "1A00").unwrap();
    let last = find(&after, "1A06");
    assert_eq!(last.description.as_deref(), Some("Ashfield to Barton"));
    assert_eq!(last.train, plain().train);
    assert_eq!(
        last.actions[1..3],
        actions(json!([
            { "kind": "stop", "location": "Ashfield", "arrive": t("07:01"),
              "depart": t("07:02"), "minDwellSeconds": 40 },
            { "kind": "pass", "time": t("07:03"), "location": "Barton", "warning": true },
        ]))
    );
    let before = timetable(vec![
        with_train(outward(created("1A01"))),
        inward(stays_here("06:20")),
    ]);
    let shuttle = expand_repeats(&before, "1A00").unwrap();
    assert_eq!(structure_codes(&shuttle), [""; 0]);
    assert!(find(&shuttle, "1A00").train.is_some());
    assert!(find(&shuttle, "1A02").train.is_none());
}

#[test]
fn turns_every_shuttle_link_into_an_ordinary_one() {
    let after = expand_repeats(&fed_shuttle(), "1A01").unwrap();
    let from = |time: &str, reference: &str| {
        action(json!({ "kind": "startNewService", "time": t(time), "fromRef": reference }))
    };
    let next = |time: &str, reference: &str| {
        action(json!({ "kind": "finishNewService", "time": t(time), "nextRef": reference }))
    };
    let first = |reference: &str| find(&after, reference).actions[0].clone();
    let last = |reference: &str| find(&after, reference).actions.last().unwrap().clone();
    assert_eq!(last("5X00"), next("06:00", "1A00"));
    assert_eq!(first("1A00"), from("06:00", "5X00"));
    assert_eq!(first("1A02"), from("06:20", "1A01"));
    assert_eq!(last("1A01"), next("06:20", "1A02"));
    assert_eq!(last("1A07"), next("07:20", "5Y00"));
    assert_eq!(first("5Y00"), from("07:20", "1A07"));
}

#[test]
fn matches_both_ends_of_a_shuttle_whose_times_are_a_few_seconds_apart() {
    let before = timetable(vec![
        with_train(outward(created("1A01"))),
        inward(stays_here("06:20:08")),
    ]);
    assert_eq!(structure_codes(&before), [""; 0]);
    let after = expand_repeats(&before, "1A00").unwrap();
    assert_eq!(structure_codes(&after), [""; 0]);
    assert_eq!(
        find(&after, "1A02").actions[0],
        action(json!({ "kind": "startNewService", "time": t("06:20:08"), "fromRef": "1A01" }))
    );
    assert_eq!(
        find(&after, "1A07").actions.last(),
        Some(&action(json!({ "kind": "finishRemainHere" })))
    );
}

#[test]
fn expands_a_shuttle_that_alternates_with_itself() {
    let before = timetable(vec![with_train(repeating(
        "1A00",
        json!([created("1A00"), stays_here("06:20")]),
    ))]);
    let after = expand_repeats(&before, "1A00").unwrap();
    assert_eq!(structure_codes(&after), [""; 0]);
    assert_eq!(refs(&after), ["1A00", "1A02", "1A04", "1A06"]);
}

#[test]
fn gives_free_references() {
    for (reference, increment, expected) in [
        ("1A05", 0, ["1A05", "2-1A05", "3-1A05", "4-1A05"]),
        ("1A98", 1, ["1A98", "1A99", "1A00", "2-1A01"]),
        ("LV1A05", 2, ["LV1A05", "LV1A07", "LV1A09", "LV1A11"]),
    ] {
        let mut first = plain();
        first.reference = reference.to_owned();
        first.repeat.as_mut().unwrap().headcode_increment = increment;
        let taken = service(json!({ "ref": "1A01", "train": train(),
            "actions": [start("09:00", 0, 1), { "kind": "finishRemainHere" }] }));
        let after = expand_repeats(&timetable(vec![first, taken]), reference).unwrap();
        assert_eq!(structure_codes(&after), [""; 0]);
        assert_eq!(refs(&after)[..4], expected);
        assert_eq!(refs(&after)[4], "1A01");
    }
}

#[test]
fn leaves_alone_what_does_not_repeat_or_is_linked_to_other_repeats() {
    let once = timetable(vec![feeder()]);
    assert_eq!(repeat_group(&once, "5X00"), None);
    assert_eq!(expand_repeats(&once, "5X00"), None);
    assert_eq!(expand_repeats(&once, "gone"), None);

    let mut uneven = timetable(join());
    uneven.services[1].repeat.as_mut().unwrap().count = 2;
    let mismatch = repeat_group(&uneven, "1A00").unwrap().mismatch.unwrap();
    assert_eq!(mismatch.reference, "2B01");
    assert_eq!(expand_repeats(&uneven, "1A00"), None);
}

#[test]
fn counts_the_services_it_will_make() {
    let before = fed_shuttle();
    let group = repeat_group(&before, "1A00").unwrap();
    let names = |services: &[&Service]| {
        services
            .iter()
            .map(|s| s.reference.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(group.total, 8);
    assert_eq!(names(&group.services), ["1A00", "1A01"]);
    assert_eq!(names(&group.edges), ["5X00", "5Y00"]);
}

#[test]
fn keeps_every_headcode_with_thousands_of_runs_and_no_increase() {
    let mut services = chain().to_vec();
    for service in &mut services {
        service.repeat = Some(Repeat {
            interval_minutes: 1.0,
            headcode_increment: 0,
            count: 4999,
        });
    }
    let after = expand_repeats(&timetable(services), "1A00").unwrap();
    assert_eq!(structure_codes(&after), [""; 0]);
    let all = refs(&after);
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), 15_000);
    assert!(all.iter().all(|r| r.len() <= MAX_SERVICE_REF_LENGTH));
    assert_eq!(
        all.iter()
            .map(|r| headcode_of(r))
            .collect::<BTreeSet<_>>()
            .len(),
        3
    );
}
