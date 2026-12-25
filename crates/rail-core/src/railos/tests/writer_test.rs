use indexmap::IndexMap;
use proptest::prelude::*;
use serde_json::Value;

use super::super::{convert_railos_timetable, write_railos_timetable};
use crate::timetable::{
    Action, Cell, ChangeDescription, ChangeDirection, ChangeMaxSpeed, FinishExit, FinishJoin,
    FinishNewService, FinishRemainHere, FinishShuttleNewService, FinishShuttleRemainHere,
    FinishToShuttle, JoinedBy, Pass, Repeat, SERIALIZED_TIMETABLE_VERSION, Service, SimTime, Split,
    StartFromShuttle, StartFromSplit, StartNew, StartNewService, StartNewShuttle, StartShuttle,
    Stop, Timetable, TimetableComment, TrainSpec, entries_of, with_entries,
};

fn at(hours: u32, minutes: u32, seconds: u32) -> SimTime {
    f64::from(hours * 3600 + minutes * 60 + seconds)
}

fn train() -> TrainSpec {
    TrainSpec {
        start_speed_kmh: 0.0,
        max_speed_kmh: 120.0,
        mass_tonnes: 100.0,
        brake_force_tonnes: 60.5,
        power_kw: 1500.0,
        signaller_speed_kmh: None,
    }
}

fn take_over() -> Action {
    Action::StartNewService(StartNewService {
        warning: None,
        time: at(6, 0, 0),
        from_ref: "1A00".to_owned(),
    })
}

fn remain() -> Action {
    Action::FinishRemainHere(FinishRemainHere { warning: None })
}

fn svc(reference: &str, actions: Vec<Action>) -> Service {
    Service {
        reference: reference.to_owned(),
        description: None,
        train: None,
        actions,
        repeat: None,
    }
}

fn middle(actions: Vec<Action>) -> Service {
    let mut all = vec![take_over()];
    all.extend(actions);
    all.push(remain());
    svc("1A01", all)
}

fn write_services(services: Vec<Service>) -> (String, Vec<String>) {
    let tt = Timetable {
        version: SERIALIZED_TIMETABLE_VERSION,
        title: None,
        start_time: at(6, 0, 0),
        services,
        comments: Vec::new(),
    };
    let res = write_railos_timetable(&tt);
    (res.text, res.warnings)
}

fn entries(text: &str) -> Vec<&str> {
    let parts: Vec<&str> = text.split('\0').collect();
    if parts.len() <= 2 {
        Vec::new()
    } else {
        parts[1..parts.len() - 1].to_vec()
    }
}

/// why: an absent flag and a false one mean the same, as do an absent share and the half it stands for, and a file keeps no such difference. Nor does it label a lone time.
fn meaning(tt: &Timetable) -> Value {
    let mut value = serde_json::to_value(tt).unwrap();
    if let Some(obj) = value.as_object_mut() {
        obj.remove("title");
        obj.remove("comments");
        obj.remove("version");
        if let Some(services) = obj.get_mut("services").and_then(Value::as_array_mut) {
            for service in services {
                let Some(s) = service.as_object_mut() else {
                    continue;
                };
                if s.get("description").and_then(Value::as_str) == Some("") {
                    s.remove("description");
                }
                if let Some(actions) = s.get_mut("actions").and_then(Value::as_array_mut) {
                    for action in actions {
                        let Some(a) = action.as_object_mut() else {
                            continue;
                        };
                        let warn = a.get("warning").and_then(Value::as_bool) == Some(true);
                        a.insert("warning".to_owned(), Value::Bool(warn));
                        let kind = a
                            .get("kind")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        if kind == "stop" {
                            let has_arrive = a.contains_key("arrive");
                            let has_depart = a.contains_key("depart");
                            if !has_arrive || !has_depart {
                                let only = a.remove("arrive").or_else(|| a.remove("depart"));
                                if let Some(only) = only {
                                    a.insert("only".to_owned(), only);
                                }
                            }
                        } else if kind == "startNew" {
                            let sc =
                                a.get("signallerControl").and_then(Value::as_bool) == Some(true);
                            a.insert("signallerControl".to_owned(), Value::Bool(sc));
                        } else if kind == "frontSplit" || kind == "rearSplit" {
                            a.entry("massPercent".to_owned())
                                .or_insert_with(|| Value::from(50.0));
                            a.entry("powerPercent".to_owned())
                                .or_insert_with(|| Value::from(50.0));
                        }
                    }
                }
            }
        }
    }
    value
}

#[test]
fn writes_start_time_and_nul_ended_services() {
    let (text, warnings) = write_services(vec![
        svc("1A01", vec![take_over(), remain()]),
        svc("1A02", vec![take_over(), remain()]),
    ]);
    assert!(warnings.is_empty());
    assert_eq!(
        text,
        "06:00\r\n\x001A01,06:00;Sns;1A00,Frh\x001A02,06:00;Sns;1A00,Frh\0"
    );
}

#[test]
fn writes_and_round_trips_every_action_kind() {
    let rear = Cell { gx: -3, gy: 0 };
    let front = Cell { gx: 4, gy: 5 };
    let time = at(6, 5, 0);
    let cases: Vec<(&str, Action, Vec<Action>, bool)> = vec![
        (
            "06:05;Snt;N3-0 4-N5",
            Action::StartNew(StartNew {
                warning: None,
                time,
                rear,
                front,
                signaller_control: None,
            }),
            vec![remain()],
            true,
        ),
        (
            "06:05;Snt-sh;N3-0 4-N5;1B01",
            Action::StartNewShuttle(StartNewShuttle {
                warning: None,
                time,
                rear,
                front,
                other_ref: "1B01".to_owned(),
            }),
            vec![remain()],
            true,
        ),
        (
            "06:05;Sfs;1B01",
            Action::StartFromSplit(StartFromSplit {
                warning: None,
                time,
                from_ref: "1B01".to_owned(),
            }),
            vec![remain()],
            false,
        ),
        (
            "06:05;Sns;1B01",
            Action::StartNewService(StartNewService {
                warning: None,
                time,
                from_ref: "1B01".to_owned(),
            }),
            vec![remain()],
            false,
        ),
        (
            "06:05;Sns-sh;1B02;1B01",
            Action::StartShuttle(StartShuttle {
                warning: None,
                time,
                from_ref: "1B01".to_owned(),
                other_ref: "1B02".to_owned(),
            }),
            vec![remain()],
            false,
        ),
        (
            "06:05;Sns-fsh;1B01",
            Action::StartFromShuttle(StartFromShuttle {
                warning: None,
                time,
                from_ref: "1B01".to_owned(),
            }),
            vec![remain()],
            false,
        ),
        (
            "06:05;Halt",
            Action::Stop(Stop {
                warning: None,
                location: "Halt".to_owned(),
                arrive: None,
                depart: Some(time),
                min_dwell_seconds: None,
            }),
            vec![],
            false,
        ),
        (
            "06:05;06:07;Halt;45",
            Action::Stop(Stop {
                warning: None,
                location: "Halt".to_owned(),
                arrive: Some(time),
                depart: Some(at(6, 7, 0)),
                min_dwell_seconds: Some(45.0),
            }),
            vec![],
            false,
        ),
        (
            "W06:05;pas;Halt",
            Action::Pass(Pass {
                warning: Some(true),
                time,
                location: "Halt".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "06:05;cdt",
            Action::ChangeDirection(ChangeDirection {
                warning: None,
                time,
            }),
            vec![],
            false,
        ),
        (
            "06:05;fsp;1B01",
            Action::FrontSplit(Split {
                warning: None,
                time,
                new_ref: "1B01".to_owned(),
                mass_percent: None,
                power_percent: None,
            }),
            vec![],
            false,
        ),
        (
            "06:05;rsp;1B01;30-0",
            Action::RearSplit(Split {
                warning: None,
                time,
                new_ref: "1B01".to_owned(),
                mass_percent: Some(30.0),
                power_percent: Some(0.0),
            }),
            vec![],
            false,
        ),
        (
            "06:05;rsp;1B01;30-50",
            Action::RearSplit(Split {
                warning: None,
                time,
                new_ref: "1B01".to_owned(),
                mass_percent: Some(30.0),
                power_percent: None,
            }),
            vec![],
            false,
        ),
        (
            "06:05;jbo;1B01",
            Action::JoinedBy(JoinedBy {
                warning: None,
                time,
                other_ref: "1B01".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "06:05;dsc;To Leeds",
            Action::ChangeDescription(ChangeDescription {
                warning: None,
                time,
                description: "To Leeds".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "06:05;cms;90",
            Action::ChangeMaxSpeed(ChangeMaxSpeed {
                warning: None,
                time,
                max_speed_kmh: 90.0,
            }),
            vec![],
            false,
        ),
        (
            "06:05;Fns;1B01",
            Action::FinishNewService(FinishNewService {
                warning: None,
                time,
                next_ref: "1B01".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "06:05;Fjo;1B01",
            Action::FinishJoin(FinishJoin {
                warning: None,
                time,
                other_ref: "1B01".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "06:05;F-nshs;1B01",
            Action::FinishToShuttle(FinishToShuttle {
                warning: None,
                time,
                next_ref: "1B01".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "Frh",
            Action::FinishRemainHere(FinishRemainHere { warning: None }),
            vec![],
            false,
        ),
        (
            "W06:05;Fns;1B01",
            Action::FinishNewService(FinishNewService {
                warning: Some(true),
                time,
                next_ref: "1B01".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "06:05;Fer;N3-0 4-N5",
            Action::FinishExit(FinishExit {
                warning: None,
                time,
                exits: vec![rear, front],
            }),
            vec![],
            false,
        ),
        (
            "06:05;Frh-sh;1B01",
            Action::FinishShuttleRemainHere(FinishShuttleRemainHere {
                warning: None,
                time,
                other_ref: "1B01".to_owned(),
            }),
            vec![],
            false,
        ),
        (
            "06:05;Fns-sh;1B02;1B01",
            Action::FinishShuttleNewService(FinishShuttleNewService {
                warning: None,
                time,
                next_ref: "1B01".to_owned(),
                other_ref: "1B02".to_owned(),
            }),
            vec![],
            false,
        ),
    ];

    for (expected_field, action, trailing, creates) in cases {
        let mut actions = Vec::new();
        if crate::timetable::is_start_action(&action) {
            actions.push(action.clone());
            actions.extend(trailing);
        } else if crate::timetable::is_finish_action(&action) {
            actions.push(take_over());
            actions.push(action.clone());
        } else {
            actions.push(take_over());
            actions.push(action.clone());
            actions.push(remain());
        }
        let mut one = svc("1A01", actions);
        if creates {
            one.description = Some("Up".to_owned());
            one.train = Some(train());
        }
        let (text, warnings) = write_services(vec![one.clone()]);
        assert!(warnings.is_empty(), "{expected_field}: {warnings:?}");
        assert!(
            text.split([',', '\0']).any(|f| f == expected_field),
            "expected {expected_field} in {text}"
        );
        let back = convert_railos_timetable(&text, None).unwrap();
        let original = Timetable {
            version: SERIALIZED_TIMETABLE_VERSION,
            title: None,
            start_time: at(6, 0, 0),
            services: vec![one],
            comments: Vec::new(),
        };
        assert_eq!(
            meaning(&back.timetable),
            meaning(&original),
            "{expected_field}"
        );
    }
}

#[test]
fn writes_train_figures_and_repeats() {
    let mut s = svc(
        "1A01",
        vec![
            Action::StartNew(StartNew {
                warning: None,
                time: at(6, 5, 0),
                rear: Cell { gx: -3, gy: 0 },
                front: Cell { gx: 4, gy: 5 },
                signaller_control: None,
            }),
            remain(),
        ],
    );
    s.description = Some("Up".to_owned());
    let mut t = train();
    t.signaller_speed_kmh = Some(30.0);
    s.train = Some(t);
    s.repeat = Some(Repeat {
        interval_minutes: 30.0,
        headcode_increment: 2,
        count: 4,
    });
    let (text, warnings) = write_services(vec![s]);
    assert!(warnings.is_empty());
    assert_eq!(
        entries(&text),
        vec!["1A01;Up;0;120;100;60.5;1500;30,06:05;Snt;N3-0 4-N5,Frh,R;30;2;4"]
    );
}

#[test]
fn writes_signaller_start_alone_with_warnings() {
    let mut s = svc(
        "1A01",
        vec![
            Action::StartNew(StartNew {
                warning: Some(true),
                time: at(6, 5, 0),
                rear: Cell { gx: -3, gy: 0 },
                front: Cell { gx: 4, gy: 5 },
                signaller_control: Some(true),
            }),
            remain(),
        ],
    );
    s.description = Some("Up".to_owned());
    s.train = Some(train());
    let (text, warnings) = write_services(vec![s]);
    assert_eq!(
        entries(&text),
        vec!["1A01;Up;0;120;100;60.5;1500,06:05;Snt;N3-0 4-N5;S"]
    );
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].contains("everything after its start was left out"));
    assert!(warnings[1].contains("the warning on its start was left out"));
}

#[test]
fn adjusts_values_and_warns() {
    let time = at(6, 5, 0);
    let rear = Cell { gx: -3, gy: 0 };
    let cases: Vec<(Service, &str, &str)> = vec![
        (
            middle(vec![Action::ChangeDirection(ChangeDirection {
                warning: None,
                time: at(6, 5, 59),
            })]),
            "06:05;cdt",
            "Service \"1A01\": 1 time lost the seconds",
        ),
        (
            middle(vec![Action::Pass(Pass {
                warning: None,
                time,
                location: "Hull, Paragon".to_owned(),
            })]),
            "06:05;pas;Hull Paragon",
            "\"Hull, Paragon\" was written as \"Hull Paragon\"",
        ),
        (
            middle(vec![Action::ChangeDescription(ChangeDescription {
                warning: None,
                time,
                description: "a\0b\u{6771}".to_owned(),
            })]),
            "06:05;dsc;a b?",
            "was written as \"a b?\"",
        ),
        (
            middle(vec![Action::ChangeDescription(ChangeDescription {
                warning: None,
                time,
                description: "x".repeat(61),
            })]),
            "06:05;dsc;xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            "new description",
        ),
        (
            middle(vec![Action::Stop(Stop {
                warning: None,
                location: "Halt".to_owned(),
                arrive: None,
                depart: Some(time),
                min_dwell_seconds: Some(10.0),
            })]),
            "06:05;Halt;30",
            "minimum dwell 10 was written as 30",
        ),
        (
            middle(vec![Action::ChangeMaxSpeed(ChangeMaxSpeed {
                warning: None,
                time,
                max_speed_kmh: 90.4,
            })]),
            "06:05;cms;90",
            "new maximum speed 90.4 was rounded",
        ),
        (
            middle(vec![Action::Stop(Stop {
                warning: None,
                location: "Halt".to_owned(),
                arrive: Some(time),
                depart: None,
                min_dwell_seconds: None,
            })]),
            "06:05;Halt",
            "booked as its arrival, but RailOS will read it as its departure",
        ),
        (
            svc(
                "1A01",
                vec![
                    take_over(),
                    Action::FinishExit(FinishExit {
                        warning: None,
                        time,
                        exits: vec![rear, rear],
                    }),
                ],
            ),
            "06:05;Fer;N3-0",
            "an exit listed twice",
        ),
        (
            svc(
                "1A01",
                vec![
                    take_over(),
                    Action::FinishRemainHere(FinishRemainHere {
                        warning: Some(true),
                    }),
                ],
            ),
            "Frh",
            "the warning on its finish was left out",
        ),
        (
            svc(
                "1A01",
                vec![
                    take_over(),
                    Action::FinishJoin(FinishJoin {
                        warning: Some(true),
                        time,
                        other_ref: "1B01".to_owned(),
                    }),
                ],
            ),
            "06:05;Fjo;1B01",
            "the warning on its finish was left out",
        ),
        (
            middle(vec![Action::Stop(Stop {
                warning: None,
                location: "Halt".to_owned(),
                arrive: None,
                depart: Some(time),
                min_dwell_seconds: Some(31.0),
            })]),
            "06:05;Halt",
            "minimum dwell 31 at \"Halt\" was left out",
        ),
        (
            {
                let mut s = svc(
                    "1A01",
                    vec![
                        take_over(),
                        Action::Stop(Stop {
                            warning: None,
                            location: "Halt".to_owned(),
                            arrive: Some(at(94, 0, 0)),
                            depart: Some(at(95, 0, 0)),
                            min_dwell_seconds: None,
                        }),
                        remain(),
                    ],
                );
                s.repeat = Some(Repeat {
                    interval_minutes: 60.0,
                    headcode_increment: 2,
                    count: 1,
                });
                s
            },
            "94:00;95:00;Halt",
            "its repeats were left out",
        ),
    ];

    for (one, field, needle) in cases {
        let (text, warnings) = write_services(vec![one]);
        assert!(
            text.split([',', '\0']).any(|f| f == field),
            "expected {field} in {text}"
        );
        assert_eq!(warnings.len(), 1, "{needle}: {warnings:?}");
        assert!(
            warnings[0].contains(needle),
            "expected {needle} in {}",
            warnings[0]
        );
    }
}

#[test]
fn leaves_out_invalid_actions_and_services() {
    let time = at(6, 5, 0);
    let bad_actions: Vec<Action> = vec![
        Action::Stop(Stop {
            warning: None,
            location: String::new(),
            arrive: None,
            depart: Some(time),
            min_dwell_seconds: None,
        }),
        Action::Stop(Stop {
            warning: None,
            location: "Halt".to_owned(),
            arrive: None,
            depart: None,
            min_dwell_seconds: None,
        }),
        Action::Pass(Pass {
            warning: None,
            time,
            location: "cdt".to_owned(),
        }),
        Action::Pass(Pass {
            warning: None,
            time,
            location: "12:30 Halt".to_owned(),
        }),
        Action::ChangeDirection(ChangeDirection {
            warning: None,
            time: at(96, 0, 0),
        }),
        Action::JoinedBy(JoinedBy {
            warning: None,
            time,
            other_ref: "*A01".to_owned(),
        }),
    ];
    for action in bad_actions {
        let kind = action.kind();
        let (text, warnings) = write_services(vec![middle(vec![action])]);
        assert_eq!(entries(&text), vec!["1A01,06:00;Sns;1A00,Frh"]);
        assert!(
            warnings[0].contains(&format!(
                "Service \"1A01\": action 2 ({kind}) was left out:"
            )),
            "{warnings:?}"
        );
    }

    let long_passes: Vec<Action> = (0..200)
        .map(|_| {
            Action::Pass(Pass {
                warning: None,
                time,
                location: "x".repeat(60),
            })
        })
        .collect();
    let bad_services: Vec<Service> = vec![
        svc("1A01", vec![]),
        svc("1A01", vec![take_over()]),
        svc("1A01", vec![remain()]),
        middle(vec![remain()]),
        svc(
            "1A01",
            vec![
                Action::StartNew(StartNew {
                    warning: None,
                    time,
                    rear: Cell { gx: 0, gy: 0 },
                    front: Cell { gx: 1, gy: 0 },
                    signaller_control: None,
                }),
                remain(),
            ],
        ),
        svc("A1", vec![take_over(), remain()]),
        svc("*1A01", vec![take_over(), remain()]),
        svc("a,1A01", vec![take_over(), remain()]),
        svc(
            "1A01",
            vec![
                take_over(),
                Action::FinishExit(FinishExit {
                    warning: None,
                    time,
                    exits: vec![],
                }),
            ],
        ),
        middle(long_passes),
    ];
    for broken in bad_services {
        let name = broken.reference.clone();
        let (text, warnings) =
            write_services(vec![broken, svc("2B01", vec![take_over(), remain()])]);
        assert_eq!(entries(&text), vec!["2B01,06:00;Sns;1A00,Frh"]);
        assert!(
            warnings[0].contains(&format!("Service \"{name}\" was left out: ")),
            "{name}: {warnings:?}"
        );
    }
}

#[test]
fn handles_broken_links_comments_duplicates_and_limits() {
    let (_, warnings) = write_services(vec![
        svc("1A00", vec![]),
        svc("1A01", vec![take_over(), remain()]),
    ]);
    assert!(
        warnings
            .last()
            .unwrap()
            .starts_with("Service \"1A01\" refers to \"1A00\"")
    );

    let (text, warnings) = write_services(vec![
        svc("1A01", vec![take_over(), remain()]),
        svc("1A01", vec![take_over(), remain()]),
    ]);
    assert!(text.contains("1A01"));
    assert!(warnings[0].contains("another service has the same reference"));

    let empty = write_railos_timetable(&Timetable {
        version: SERIALIZED_TIMETABLE_VERSION,
        title: None,
        start_time: at(100, 0, 0),
        services: Vec::new(),
        comments: Vec::new(),
    });
    assert_eq!(empty.text, "95:59\r\n\0");
    assert!(empty.warnings[0].contains("start time was written as 95:59"));
    assert!(empty.warnings[1].contains("has no services"));

    let commented = write_railos_timetable(&Timetable {
        version: SERIALIZED_TIMETABLE_VERSION,
        title: None,
        start_time: at(6, 0, 0),
        services: vec![
            svc("1A01", vec![take_over(), remain()]),
            svc("BAD!", vec![take_over(), remain()]),
            svc("1A02", vec![take_over(), remain()]),
        ],
        comments: vec![
            TimetableComment {
                text: "Up; all, day".to_owned(),
                above: 0,
            },
            TimetableComment {
                text: String::new(),
                above: 1,
            },
            TimetableComment {
                text: "To \u{2192}\nBarton".to_owned(),
                above: 2,
            },
            TimetableComment {
                text: "End".to_owned(),
                above: 3,
            },
        ],
    });
    let heads: Vec<&str> = entries(&commented.text)
        .into_iter()
        .map(|entry| entry.split(",06").next().unwrap_or(entry))
        .collect();
    assert_eq!(
        heads,
        vec!["*Up; all, day", "1A01", "*", "*To ? Barton", "1A02", "*End"]
    );
    assert_eq!(
        commented.warnings,
        vec![
            "Service \"BAD!\" was left out: RailOS cannot use \"BAD!\" as a service reference, which must be 4 to 8 characters and end in four letters or digits.",
            "The comment \"To →\nBarton\" was written as \"To ? Barton\".",
        ]
    );

    let long_comment = write_railos_timetable(&Timetable {
        version: SERIALIZED_TIMETABLE_VERSION,
        title: None,
        start_time: at(6, 0, 0),
        services: vec![svc("1A01", vec![take_over(), remain()])],
        comments: vec![TimetableComment {
            text: "x".repeat(20_000),
            above: 0,
        }],
    });
    assert_eq!(entries(&long_comment.text)[0].len(), 9999);
    assert!(long_comment.warnings[0].contains("was cut short"));
}

fn arb_minute() -> impl Strategy<Value = SimTime> {
    (0u32..=(80 * 60)).prop_map(|m| f64::from(m * 60))
}

fn arb_ref() -> impl Strategy<Value = String> {
    prop::sample::select(vec!["1A01", "2B02", "AB1C03", "x y 5Z99"]).prop_map(str::to_owned)
}

fn arb_place() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "Halt",
        "St. James' Park",
        "1st Caf\u{00e9}",
        "Mill \u{2013} W",
    ])
    .prop_map(str::to_owned)
}

fn arb_cell() -> impl Strategy<Value = Cell> {
    (-99i32..=99, -99i32..=99).prop_map(|(gx, gy)| Cell { gx, gy })
}

fn arb_warning() -> impl Strategy<Value = Option<bool>> {
    prop::sample::select(vec![None, Some(true)])
}

fn arb_creating() -> impl Strategy<Value = Action> {
    prop_oneof![
        (arb_warning(), arb_minute(), arb_cell(), arb_cell()).prop_map(
            |(warning, time, rear, front)| {
                Action::StartNew(StartNew {
                    warning,
                    time,
                    rear,
                    front,
                    signaller_control: None,
                })
            }
        ),
        (
            arb_warning(),
            arb_minute(),
            arb_cell(),
            arb_cell(),
            arb_ref()
        )
            .prop_map(|(warning, time, rear, front, other_ref)| {
                Action::StartNewShuttle(StartNewShuttle {
                    warning,
                    time,
                    rear,
                    front,
                    other_ref,
                })
            }),
    ]
}

fn arb_continuing() -> impl Strategy<Value = Action> {
    prop_oneof![
        (arb_warning(), arb_minute(), arb_ref()).prop_map(|(warning, time, from_ref)| {
            Action::StartFromSplit(StartFromSplit {
                warning,
                time,
                from_ref,
            })
        }),
        (arb_warning(), arb_minute(), arb_ref()).prop_map(|(warning, time, from_ref)| {
            Action::StartNewService(StartNewService {
                warning,
                time,
                from_ref,
            })
        }),
        (arb_warning(), arb_minute(), arb_ref()).prop_map(|(warning, time, from_ref)| {
            Action::StartFromShuttle(StartFromShuttle {
                warning,
                time,
                from_ref,
            })
        }),
        (arb_warning(), arb_minute(), arb_ref(), arb_ref()).prop_map(
            |(warning, time, from_ref, other_ref)| {
                Action::StartShuttle(StartShuttle {
                    warning,
                    time,
                    from_ref,
                    other_ref,
                })
            }
        ),
    ]
}

fn arb_intermediate() -> impl Strategy<Value = Action> {
    prop_oneof![
        (
            arb_warning(),
            arb_place(),
            arb_minute(),
            arb_minute(),
            prop::sample::select(vec![None, Some(90.0)])
        )
            .prop_map(|(warning, location, arrive, depart, min_dwell_seconds)| {
                Action::Stop(Stop {
                    warning,
                    location,
                    arrive: Some(arrive),
                    depart: Some(depart),
                    min_dwell_seconds,
                })
            }),
        (arb_warning(), arb_minute(), arb_place()).prop_map(|(warning, time, location)| {
            Action::Pass(Pass {
                warning,
                time,
                location,
            })
        }),
        (arb_warning(), arb_minute()).prop_map(|(warning, time)| {
            Action::ChangeDirection(ChangeDirection { warning, time })
        }),
        (
            arb_warning(),
            arb_minute(),
            arb_ref(),
            prop::sample::select(vec![(None, None), (Some(1.0), Some(100.0))])
        )
            .prop_map(|(warning, time, new_ref, (mass_percent, power_percent))| {
                Action::FrontSplit(Split {
                    warning,
                    time,
                    new_ref,
                    mass_percent,
                    power_percent,
                })
            }),
        (
            arb_warning(),
            arb_minute(),
            arb_ref(),
            prop::sample::select(vec![(None, None), (Some(1.0), Some(100.0))])
        )
            .prop_map(|(warning, time, new_ref, (mass_percent, power_percent))| {
                Action::RearSplit(Split {
                    warning,
                    time,
                    new_ref,
                    mass_percent,
                    power_percent,
                })
            }),
        (arb_warning(), arb_minute(), arb_ref()).prop_map(|(warning, time, other_ref)| {
            Action::JoinedBy(JoinedBy {
                warning,
                time,
                other_ref,
            })
        }),
        (arb_warning(), arb_minute(), arb_place()).prop_map(|(warning, time, description)| {
            Action::ChangeDescription(ChangeDescription {
                warning,
                time,
                description,
            })
        }),
        (arb_warning(), arb_minute(), 10u32..=400).prop_map(|(warning, time, max_speed)| {
            Action::ChangeMaxSpeed(ChangeMaxSpeed {
                warning,
                time,
                max_speed_kmh: f64::from(max_speed),
            })
        }),
    ]
}

fn arb_finish() -> impl Strategy<Value = Action> {
    prop_oneof![
        Just(Action::FinishRemainHere(FinishRemainHere { warning: None })),
        (arb_warning(), arb_minute(), arb_ref()).prop_map(|(warning, time, next_ref)| {
            Action::FinishNewService(FinishNewService {
                warning,
                time,
                next_ref,
            })
        }),
        (arb_minute(), arb_ref()).prop_map(|(time, other_ref)| {
            Action::FinishJoin(FinishJoin {
                warning: None,
                time,
                other_ref,
            })
        }),
        (arb_warning(), arb_minute(), arb_ref()).prop_map(|(warning, time, next_ref)| {
            Action::FinishToShuttle(FinishToShuttle {
                warning,
                time,
                next_ref,
            })
        }),
        (
            arb_warning(),
            arb_minute(),
            prop::collection::hash_set(arb_cell(), 1..=3)
        )
            .prop_map(|(warning, time, exits)| {
                Action::FinishExit(FinishExit {
                    warning,
                    time,
                    exits: exits.into_iter().collect(),
                })
            }),
        (arb_warning(), arb_minute(), arb_ref()).prop_map(|(warning, time, other_ref)| {
            Action::FinishShuttleRemainHere(FinishShuttleRemainHere {
                warning,
                time,
                other_ref,
            })
        }),
        (arb_warning(), arb_minute(), arb_ref(), arb_ref()).prop_map(
            |(warning, time, next_ref, other_ref)| {
                Action::FinishShuttleNewService(FinishShuttleNewService {
                    warning,
                    time,
                    next_ref,
                    other_ref,
                })
            }
        ),
    ]
}

fn arb_train() -> impl Strategy<Value = TrainSpec> {
    (
        0u32..=400,
        10u32..=400,
        101u32..=10_000,
        prop::sample::select(vec![100.0, 100.25]),
        0u32..=100_000,
    )
        .prop_map(
            |(start_speed, max_speed, mass, brake_force, power)| TrainSpec {
                start_speed_kmh: f64::from(start_speed),
                max_speed_kmh: f64::from(max_speed),
                mass_tonnes: f64::from(mass),
                brake_force_tonnes: brake_force,
                power_kw: f64::from(power),
                signaller_speed_kmh: None,
            },
        )
}

fn settle_lone_times(actions: Vec<Action>, lone: bool) -> Vec<Action> {
    let mut seen = false;
    actions
        .into_iter()
        .map(|action| match action {
            Action::Pass(_) => {
                seen = true;
                action
            }
            Action::Stop(stop) if lone => {
                let (arrive, depart) = if seen {
                    (stop.arrive, None)
                } else {
                    (None, stop.arrive)
                };
                seen = true;
                Action::Stop(Stop {
                    warning: stop.warning,
                    location: stop.location,
                    arrive,
                    depart,
                    min_dwell_seconds: None,
                })
            }
            Action::Stop(_) => {
                seen = true;
                action
            }
            other => other,
        })
        .collect()
}

fn arb_service_with_ref(reference: String) -> impl Strategy<Value = Service> {
    let lead = prop_oneof![
        (arb_train(), arb_place(), arb_creating()).prop_map(|(t, d, start)| (
            Some(d),
            Some(t),
            start
        )),
        arb_continuing().prop_map(|start| (None, None, start)),
    ];
    let rep = prop::sample::select(vec![
        None,
        Some(Repeat {
            interval_minutes: 60.0,
            headcode_increment: 2,
            count: 12,
        }),
    ]);
    (
        lead,
        prop::collection::vec(arb_intermediate(), 0..=6),
        any::<bool>(),
        arb_finish(),
        rep,
    )
        .prop_map(
            move |((description, train, start), middle, lone, end, repeat)| {
                let mut actions = vec![start];
                actions.extend(middle);
                actions.push(end);
                Service {
                    reference: reference.clone(),
                    description,
                    train,
                    actions: settle_lone_times(actions, lone),
                    repeat,
                }
            },
        )
}

fn arb_holdable_timetable() -> impl Strategy<Value = Timetable> {
    let refs = prop::collection::hash_set(arb_ref(), 1..=4);
    let comments = prop::collection::vec(
        (
            prop::sample::select(vec!["", "LO to Chingford", " Caf\u{00e9}; \u{2013}, *x*"])
                .prop_map(str::to_owned),
            0usize..=4,
        )
            .prop_map(|(text, above)| TimetableComment { text, above }),
        0..=4,
    );
    (arb_minute(), refs, comments).prop_flat_map(|(start_time, refs, comments)| {
        let mut sorted: Vec<String> = refs.into_iter().collect();
        sorted.sort();
        let services: Vec<_> = sorted.into_iter().map(arb_service_with_ref).collect();
        (Just(start_time), services, Just(comments)).prop_map(|(start_time, services, comments)| {
            let base = Timetable {
                version: SERIALIZED_TIMETABLE_VERSION,
                title: None,
                start_time,
                services,
                comments,
            };
            let placed = entries_of(&base);
            with_entries(&base, placed.into_iter().map(|p| p.entry))
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn round_trips_every_holdable_timetable_without_warnings(timetable in arb_holdable_timetable()) {
        let written = write_railos_timetable(&timetable);
        prop_assert!(written.warnings.is_empty(), "write warnings: {:?}", written.warnings);
        let back = convert_railos_timetable(&written.text, None).unwrap();
        prop_assert!(back.warnings.is_empty(), "read warnings: {:?}", back.warnings);
        prop_assert_eq!(
            serde_json::to_value(&back.timetable).unwrap(),
            serde_json::to_value(&timetable).unwrap()
        );
    }

    #[test]
    fn never_panics_and_warns_for_changed_services(
        start_time in prop_oneof![arb_minute(), Just(at(100, 0, 0)), Just(-60.0)],
        services in prop::collection::vec(
            prop::sample::select(vec!["1A01", "2B02", "BAD!", "1A0X"])
                .prop_flat_map(|r| arb_service_with_ref(r.to_owned())),
            0..=4
        ),
    ) {
        let tt = Timetable {
            version: SERIALIZED_TIMETABLE_VERSION,
            title: None,
            start_time,
            services,
            comments: Vec::new(),
        };
        let written = write_railos_timetable(&tt);
        let back = convert_railos_timetable(&written.text, None).unwrap();
        let read: IndexMap<&str, &Service> = back
            .timetable
            .services
            .iter()
            .map(|s| (s.reference.as_str(), s))
            .collect();
        for one in &tt.services {
            let prefix = format!("Service \"{}\"", one.reference);
            if written.warnings.iter().any(|w| w.starts_with(&prefix)) {
                continue;
            }
            let same = read.get(one.reference.as_str()).copied();
            prop_assert!(same.is_some(), "missing {}", one.reference);
            let alone = |s: Vec<Service>| Timetable {
                version: SERIALIZED_TIMETABLE_VERSION,
                title: None,
                start_time: 0.0,
                services: s,
                comments: Vec::new(),
            };
            prop_assert_eq!(
                meaning(&alone(vec![same.unwrap().clone()])),
                meaning(&alone(vec![one.clone()]))
            );
        }
        if back.timetable.start_time != tt.start_time {
            prop_assert!(written.warnings.iter().any(|w| w.contains("start time was written as")));
        }
    }
}
