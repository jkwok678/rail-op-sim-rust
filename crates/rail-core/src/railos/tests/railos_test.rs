use indexmap::IndexSet;

use super::super::pieces::{Piece, link_of, links_of_tag, piece_of};
use super::super::{
    InvalidRailosFileError, RailosRailwayCounts, convert_railos_railway, convert_railos_timetable,
    decode_railos_text, encode_railos_text,
};
use super::builders::{
    ActiveInput, InactiveInput, PrefDirInput, RlyParts, TextInput, build_rly, ttb,
};
use crate::elements::Font;
use crate::map::{HomeView, NamedRef, RailMap};
use crate::timetable::{
    Action, ActionKind, Cell, FinishExit, Pass, Repeat, Stop, TimetableComment, TrainSpec,
};
use crate::track::TrackKind;

fn platforms_to_string(map: &RailMap, x: i32, y: i32) -> String {
    let t = map.track_at(x, y).unwrap();
    format!("{},{}", u8::from(t.platform1()), u8::from(t.platform2()))
}

#[test]
fn round_trips_windows_1252_characters() {
    let all_bytes: Vec<u8> = (0u8..=255).collect();
    let decoded = decode_railos_text(&all_bytes);
    let reencoded = encode_railos_text(&decoded);
    assert_eq!(reencoded, all_bytes);
    assert_eq!(decode_railos_text(&[0x80, 0x96, 0x93, 0x94]), "€–“”");
    assert_eq!(encode_railos_text("Caf\u{00e9} \u{6771}"), b"Caf\xe9 ?");
}

#[test]
fn reads_timetable_start_time_and_actions() {
    let result = convert_railos_timetable(
        &ttb(&[
            "1A01;Up train,06:10;Snt;1-N2 2-N2,06:12;06:13;Halt,06:20;pas;Junction,06:30;Fer;9-N2",
        ]),
        Some("Test"),
    )
    .unwrap();
    assert!(result.warnings.is_empty());
    assert_eq!(result.timetable.version, 1);
    assert_eq!(result.timetable.title.as_deref(), Some("Test"));
    assert_eq!(result.timetable.start_time, 6.0 * 3600.0);
    assert_eq!(result.timetable.services.len(), 1);
    let svc = &result.timetable.services[0];
    assert_eq!(svc.reference, "1A01");
    assert_eq!(svc.description.as_deref(), Some("Up train"));
    assert_eq!(svc.actions.len(), 4);
    assert_eq!(
        svc.actions[1],
        Action::Stop(Stop {
            warning: None,
            location: "Halt".to_owned(),
            arrive: Some(6.0 * 3600.0 + 720.0),
            depart: Some(6.0 * 3600.0 + 780.0),
            min_dwell_seconds: None,
        })
    );
    assert_eq!(
        svc.actions[2],
        Action::Pass(Pass {
            warning: None,
            time: 6.0 * 3600.0 + 1200.0,
            location: "Junction".to_owned(),
        })
    );
    assert_eq!(
        svc.actions[3],
        Action::FinishExit(FinishExit {
            warning: None,
            time: 6.0 * 3600.0 + 1800.0,
            exits: vec![Cell { gx: 9, gy: 2 }],
        })
    );
}

#[test]
fn handles_all_timetable_commands_warnings_specs_repeats_and_lone_times() {
    let result = convert_railos_timetable(
        &ttb(&[
            "* comment line",
            "1B01;Express;40;120;200;80;1500;30,W06:00;Snt;0-0 1-0;S,06:02;Start;30,06:04;cdt,06:05;dsc;Fast,06:06;cms;90,06:07;fsp;1B02,06:08;rsp;1B03,06:09;jbo;1B04,06:10;End;20,06:15;Fns;1B05,R;30;2;3",
            "1B02;Split,06:07;Sfs;1B01,06:12;Fjo;1B01",
            "1B05;Next,06:15;Sns;1B01,06:20;F-nshs;1B06",
            "1B06;Shuttle,06:20;Snt-sh;0-0 1-0;1B07,06:25;Frh-sh;1B07",
            "1B07;Shuttle2,06:25;Sns-sh;1B06;1B05,06:30;Fns-sh;1B06;1B08",
            "1B08;FromShuttle,06:30;Sns-fsh;1B07,WFrh",
        ]),
        None,
    )
    .unwrap();
    assert!(result.warnings.is_empty());
    assert_eq!(
        result.timetable.comments,
        vec![TimetableComment {
            text: " comment line".to_owned(),
            above: 0,
        }]
    );
    assert_eq!(result.timetable.services.len(), 6);
    assert_eq!(
        result.timetable.services[0].train,
        Some(TrainSpec {
            start_speed_kmh: 40.0,
            max_speed_kmh: 120.0,
            mass_tonnes: 200.0,
            brake_force_tonnes: 80.0,
            power_kw: 1500.0,
            signaller_speed_kmh: Some(30.0),
        })
    );
    assert_eq!(
        result.timetable.services[0].repeat,
        Some(Repeat {
            interval_minutes: 30.0,
            headcode_increment: 2,
            count: 3,
        })
    );
    let kinds: Vec<ActionKind> = result.timetable.services[0]
        .actions
        .iter()
        .map(Action::kind)
        .collect();
    assert_eq!(
        kinds,
        vec![
            ActionKind::StartNew,
            ActionKind::Stop,
            ActionKind::ChangeDirection,
            ActionKind::ChangeDescription,
            ActionKind::ChangeMaxSpeed,
            ActionKind::FrontSplit,
            ActionKind::RearSplit,
            ActionKind::JoinedBy,
            ActionKind::Stop,
            ActionKind::FinishNewService,
        ]
    );
    let last_kinds: Vec<ActionKind> = result.timetable.services[5]
        .actions
        .iter()
        .map(Action::kind)
        .collect();
    assert_eq!(
        last_kinds,
        vec![ActionKind::StartFromShuttle, ActionKind::FinishRemainHere]
    );
}

#[test]
fn renames_repeated_ref_with_isolated_warnings() {
    let text = ttb(&[
        "1A01;First,06:10;Snt;1-0 2-0,Frh",
        "1A01;Second,07:10;Snt;1-0 2-0,Frh",
    ]);
    let first = convert_railos_timetable(&text, None).unwrap();
    let second = convert_railos_timetable(&text, None).unwrap();
    let refs: Vec<&str> = first
        .timetable
        .services
        .iter()
        .map(|s| s.reference.as_str())
        .collect();
    assert_eq!(refs, vec!["1A01", "2-1A01"]);
    assert_eq!(
        first.warnings,
        vec!["duplicate service ref \"1A01\" renamed to \"2-1A01\"."]
    );
    assert_eq!(second.warnings, first.warnings);
}

#[test]
fn skips_unreadable_timetable_entry_with_warning() {
    let result = convert_railos_timetable(
        &ttb(&[
            "1A01;Bad,06:10;Snt;nonsense",
            "1A03;Truncated,06:10;Snt;1-0 2-0,06:12;cms,Frh",
            "1A02;Good,06:10;Snt;1-0 2-0,Frh",
        ]),
        None,
    )
    .unwrap();
    let refs: Vec<&str> = result
        .timetable
        .services
        .iter()
        .map(|s| s.reference.as_str())
        .collect();
    assert_eq!(refs, vec!["1A02"]);
    assert_eq!(
        result.warnings,
        vec![
            "timetable entry \"1A01;Bad,06:10;Snt;nonsense…\": incomplete start cells \"nonsense\"; skipped.",
            "timetable entry \"1A03;Truncated,06:10;Snt;1-0 2-0,06:12;c…\": missing field in \"cms\"; skipped.",
        ]
    );
}

#[test]
fn keeps_split_shares() {
    let result = convert_railos_timetable(
        &ttb(&[
            "1A01;Both,06:10;Snt;1-0 2-0,06:11;Halt,06:12;fsp;1A02;30-0,06:13;rsp;1A03;5-100,06:14;rsp;1A04,Frh",
        ]),
        None,
    )
    .unwrap();
    assert!(result.warnings.is_empty());
    let actions = &result.timetable.services[0].actions;
    match &actions[2] {
        Action::FrontSplit(s) => {
            assert_eq!(s.mass_percent, Some(30.0));
            assert_eq!(s.power_percent, Some(0.0));
        }
        other => panic!("expected FrontSplit, got {other:?}"),
    }
    match &actions[3] {
        Action::RearSplit(s) => {
            assert_eq!(s.mass_percent, Some(5.0));
            assert_eq!(s.power_percent, Some(100.0));
        }
        other => panic!("expected RearSplit, got {other:?}"),
    }
    match &actions[4] {
        Action::RearSplit(s) => {
            assert_eq!(s.mass_percent, None);
            assert_eq!(s.power_percent, None);
        }
        other => panic!("expected RearSplit, got {other:?}"),
    }
}

#[test]
fn skips_service_with_invalid_split_shares() {
    for shares in ["0-50", "100-50", "50-101", "50", "a-b", "-50"] {
        let entry = format!("1A01;Bad,06:10;Snt;1-0 2-0,06:12;fsp;1A02;{shares},Frh");
        let result = convert_railos_timetable(&ttb(&[&entry]), None).unwrap();
        assert!(result.timetable.services.is_empty(), "{shares}");
        assert!(
            result.warnings[0].contains(&format!(
                "split shares \"{shares}\" are not a mass of 1 to 99% and a power of 0 to 100%; skipped."
            )),
            "{shares}: {:?}",
            result.warnings
        );
    }
}

#[test]
fn keeps_comments_in_place_past_skipped_entry() {
    let result = convert_railos_timetable(
        &ttb(&[
            "*Up trains",
            "1A01;Good,06:10;Snt;1-0 2-0,Frh",
            "1A02;Bad,nonsense",
            " * Down , trains; all\r\nday \r\n",
            "*",
            "1A03;Good,06:10;Snt;1-0 2-0,Frh",
            "**Notes**",
        ]),
        None,
    )
    .unwrap();
    let refs: Vec<&str> = result
        .timetable
        .services
        .iter()
        .map(|s| s.reference.as_str())
        .collect();
    assert_eq!(refs, vec!["1A01", "1A03"]);
    assert_eq!(
        result.timetable.comments,
        vec![
            TimetableComment {
                text: "Up trains".to_owned(),
                above: 0,
            },
            TimetableComment {
                text: " Down , trains; all day".to_owned(),
                above: 1,
            },
            TimetableComment {
                text: String::new(),
                above: 1,
            },
            TimetableComment {
                text: "*Notes**".to_owned(),
                above: 2,
            },
        ]
    );
    assert!(result.warnings[0].contains("1A02;Bad"));
}

#[test]
fn warns_when_dropping_text_before_start_or_after_end() {
    let cases: [(&[&str], &[&str], &[&str]); 3] = [
        (&["", " "], &["", ",,", ""], &[]),
        (&["My day"], &[""], &["before the start time"]),
        (&[""], &["", "*Old"], &["after the end"]),
    ];
    for (before, after, said) in cases {
        let mut all = Vec::new();
        all.extend_from_slice(before);
        all.push("06:00");
        all.push("*Kept");
        all.extend_from_slice(after);
        let result = convert_railos_timetable(&all.join("\0"), None).unwrap();
        assert_eq!(
            result.timetable.comments,
            vec![TimetableComment {
                text: "Kept".to_owned(),
                above: 0,
            }]
        );
        assert_eq!(result.warnings.len(), said.len());
        for (warning, needle) in result.warnings.iter().zip(said.iter()) {
            assert!(warning.contains(needle), "{warning}");
        }
    }
}

#[test]
fn refuses_timetable_with_no_start_time() {
    let err = convert_railos_timetable("not a timetable", None).unwrap_err();
    assert!(matches!(err, InvalidRailosFileError(_)));
}

#[test]
fn skips_damaged_timetable_numbers() {
    let result = convert_railos_timetable(
        &ttb(&[
            "1A01;Bad dwell,06:10;Snt;1-0 2-0,06:12;Halt;x,Frh",
            "1A02;Bad speed,06:10;Snt;1-0 2-0,06:12;cms;fast,Frh",
            "1A03;Bad train;40;abc;200;80;1500,06:10;Snt;1-0 2-0,Frh",
            "1A04;Bad repeat,06:10;Snt;1-0 2-0,Frh,R;30;;3",
            "1A05;Good,06:10;Snt;1-0 2-0,Frh",
        ]),
        None,
    )
    .unwrap();
    let refs: Vec<&str> = result
        .timetable
        .services
        .iter()
        .map(|s| s.reference.as_str())
        .collect();
    assert_eq!(refs, vec!["1A05"]);
    let tails: Vec<&str> = result
        .warnings
        .iter()
        .map(|w| w.split("…\": ").nth(1).unwrap_or(w))
        .collect();
    assert_eq!(
        tails,
        vec![
            "dwell \"x\" is not a number; skipped.",
            "max speed \"fast\" is not a number; skipped.",
            "train figure \"abc\" is not a number; skipped.",
            "repeat increment \"\" is not a number; skipped.",
        ]
    );
}

#[test]
fn refuses_non_railway_and_empty_railway() {
    assert!(convert_railos_railway("hello\nworld\n", &[]).is_err());
    let err = convert_railos_railway(&build_rly(&RlyParts::default()), &[]).unwrap_err();
    assert!(err.0.contains("no track"));
}

#[test]
fn converts_active_tracks_gaps_pref_dirs_inactive_and_labels() {
    let mut straight = ActiveInput::simple(0, 1, 0, 0);
    straight.lengths = [150, 100];
    straight.speeds = [80, 100];
    straight.active_name = "Central".to_owned();

    let mut points = ActiveInput::simple(2, 7, 2, 0);
    points.lengths = [120, 60];
    points.speeds = [110, 40];

    let mut xover = ActiveInput::simple(3, 15, 3, 0);
    xover.lengths = [90, 80];
    xover.speeds = [70, 50];

    let mut bridge = ActiveInput::simple(4, 48, 4, 0);
    bridge.lengths = [100, 100];
    bridge.speeds = [90, 60];

    let mut sig3 = ActiveInput::simple(6, 68, 6, 0);
    sig3.marker = "3".to_owned();
    let mut sig2 = ActiveInput::simple(7, 69, 7, 0);
    sig2.marker = "2".to_owned();
    let mut sig_g = ActiveInput::simple(8, 70, 8, 0);
    sig_g.marker = "G".to_owned();

    let mut gap_a = ActiveInput::simple(10, 88, 10, 0);
    gap_a.partner = Some(11);
    let mut gap_b = ActiveInput::simple(11, 89, 12, 0);
    gap_b.partner = Some(10);

    let mut subway = ActiveInput::simple(15, 146, 16, 0);
    subway.location_name = "Subway".to_owned();

    let mut concourse = InactiveInput::simple(96, 0, -1);
    concourse.name = "Central".to_owned();
    let mut named = InactiveInput::simple(131, 5, -1);
    named.name = "Depot".to_owned();

    let parts = RlyParts {
        active: vec![
            straight,
            ActiveInput::simple(1, 3, 1, 0),
            points,
            xover,
            bridge,
            ActiveInput::simple(5, 60, 5, 0),
            sig3,
            sig2,
            sig_g,
            ActiveInput::simple(9, 80, 9, 0),
            gap_a,
            gap_b,
            ActiveInput::simple(12, 125, 13, 0),
            ActiveInput::simple(13, 125, 14, 0),
            ActiveInput::simple(14, 129, 15, 0),
            subway,
            ActiveInput::simple(16, 0, 17, 0),
        ],
        inactive: vec![
            InactiveInput::simple(76, 0, 0),
            InactiveInput::simple(76, 30, 0),
            concourse,
            InactiveInput::simple(97, 1, -1),
            named,
            InactiveInput::simple(144, 0, 0),
        ],
        texts: vec![
            TextInput::simple(0, 0, "Central"),
            TextInput::simple(32, -16, "Standalone Note"),
        ],
        pref_dirs: vec![
            PrefDirInput {
                tv: 12,
                e_link: 4,
                x_link: 6,
            },
            PrefDirInput {
                tv: 0,
                e_link: 2,
                x_link: 8,
            },
        ],
        ..Default::default()
    };

    let result = convert_railos_railway(&build_rly(&parts), &[]).unwrap();
    let map = &result.map;
    assert_eq!(
        result.counts,
        RailosRailwayCounts {
            track_elements: 17,
            other_elements: 6,
            labels: 2,
        }
    );

    let straight_id = map.track_id_at(0, 0).unwrap();
    let straight_t = map.track(straight_id).unwrap();
    assert_eq!(straight_t.main_length, 150.0);
    assert_eq!(straight_t.main_speed, 80.0);
    assert!(straight_t.has_platform());
    let straight_label = map
        .name_of(NamedRef::Track(straight_id))
        .and_then(|id| map.text(id))
        .unwrap();
    assert_eq!(straight_label.readable_text(), "Central");

    let points_t = map.track_at(2, 0).unwrap();
    assert_eq!(points_t.kind(), TrackKind::Switch);
    assert_eq!(points_t.main_length, 120.0);
    assert_eq!(points_t.secondary_length(), 60.0);

    assert!(map.is_linked(map.track_id_at(10, 0).unwrap()));
    assert!(map.is_linked(map.track_id_at(12, 0).unwrap()));

    assert_eq!(map.track_at(13, 0).unwrap().kind(), TrackKind::Directed);
    assert_eq!(map.track_at(14, 0).unwrap().kind(), TrackKind::Straight);

    assert_eq!(map.track_at(6, 0).unwrap().aspect(), Some(3));
    assert_eq!(map.track_at(7, 0).unwrap().aspect(), Some(2));
    assert_eq!(map.track_at(8, 0).unwrap().aspect(), Some(1));

    let foot_id = map.track_id_at(15, 0).unwrap();
    assert_eq!(
        map.text(map.name_of(NamedRef::Track(foot_id)).unwrap())
            .unwrap()
            .readable_text(),
        "Footbridge (15, 0)"
    );
    let sub_id = map.track_id_at(16, 0).unwrap();
    assert_eq!(
        map.text(map.name_of(NamedRef::Track(sub_id)).unwrap())
            .unwrap()
            .readable_text(),
        "Subway"
    );

    let depot_id = map.named_location_at(5, 1).unwrap();
    assert_eq!(
        map.text(map.name_of(NamedRef::NamedLocation(depot_id)).unwrap())
            .unwrap()
            .readable_text(),
        "Depot"
    );
    assert!(
        map.texts()
            .any(|(_, t)| t.readable_text() == "Standalone Note")
    );

    assert!(result.warnings.iter().any(|w| w.contains("piece 0")));
    assert!(result.warnings.iter().any(|w| w.contains("one-way arrow")));
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("preferred direction"))
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("platform could not be added"))
    );
}

fn font_of(colour: i64, style: i64) -> Font {
    let mut text = TextInput::simple(32, 32, "Note");
    text.colour = colour;
    text.style = style;
    let parts = RlyParts {
        active: vec![ActiveInput::simple(0, 1, 0, 0)],
        texts: vec![text],
        ..Default::default()
    };
    let result = convert_railos_railway(&build_rly(&parts), &[]).unwrap();
    result.map.texts().next().unwrap().1.font().clone()
}

#[test]
fn reads_label_colours_and_styles() {
    assert_eq!(font_of(0x0000ff, 0).color.as_deref(), Some("#ff0000"));
    assert_eq!(font_of(0x804020, 0).color.as_deref(), Some("#204080"));
    assert_eq!(font_of(0x000010, 0).color.as_deref(), Some("#100000"));

    for colour in [0, 0xffffff, -16_777_208] {
        assert_eq!(font_of(colour, 0), Font::new("Arial", 10.0));
    }

    assert_eq!(font_of(0, 1).bold, Some(true));
    assert_eq!(font_of(0, 2).italic, Some(true));
    let both = font_of(0, 12);
    assert_eq!(both.underline, Some(true));
    assert_eq!(both.strikethrough, Some(true));
    assert_eq!(both.bold, None);
    assert_eq!(both.italic, None);
}

#[test]
fn keeps_flyover_top_track_on_top() {
    let active: Vec<ActiveInput> = (0..12)
        .map(|i| ActiveInput::simple(i, 48 + i, i * 2, 0))
        .collect();
    let result = convert_railos_railway(
        &build_rly(&RlyParts {
            active,
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert!(result.warnings.is_empty());
    let mut seen = IndexSet::new();
    for i in 0..12_i64 {
        let subtype = result.map.track_at((i * 2) as i32, 0).unwrap().subtype();
        seen.insert(subtype);
        let row = links_of_tag(48 + i).unwrap();
        let mut expected = [
            link_of(i64::from(row[0])).unwrap(),
            link_of(i64::from(row[1])).unwrap(),
        ];
        expected.sort();
        assert_eq!(subtype.flyover_top_links(), Some(expected));
    }
    assert_eq!(seen.len(), 12);
}

#[test]
fn imports_home_view() {
    let home_of = |home: [i64; 2]| {
        convert_railos_railway(
            &build_rly(&RlyParts {
                active: vec![ActiveInput::simple(0, 1, 0, 0)],
                home,
                ..Default::default()
            }),
            &[],
        )
        .unwrap()
        .map
        .home()
    };
    assert_eq!(
        home_of([10, 20]),
        Some(HomeView {
            left: 9.5,
            top: -19.5,
            right: 125.5,
            bottom: -74.5,
        })
    );
    let neg = home_of([0, -5]).unwrap();
    assert_eq!(neg.left, -0.5);
    assert_eq!(neg.top, 5.5);
    assert_eq!(home_of([0, 0]), None);
}

#[test]
fn imports_every_kind_of_points() {
    let tags: Vec<i64> = (0..147).filter(|&t| piece_of(t) == Piece::Points).collect();
    assert_eq!(tags.len(), 32);
    let active: Vec<ActiveInput> = tags
        .iter()
        .enumerate()
        .map(|(i, &tag)| {
            let mut el = ActiveInput::simple(i as i64, tag, (i * 2) as i64, 0);
            el.lengths = [150, 250];
            el
        })
        .collect();
    let result = convert_railos_railway(
        &build_rly(&RlyParts {
            active,
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert!(result.warnings.is_empty());
    for (i, &tag) in tags.iter().enumerate() {
        let track = result.map.track_at((i * 2) as i32, 0).unwrap();
        let row = links_of_tag(tag).unwrap();
        let pair = |a: i8, b: i8| {
            let la = link_of(i64::from(a)).unwrap();
            let lb = link_of(i64::from(b)).unwrap();
            if la < lb { (la, lb) } else { (lb, la) }
        };
        let mut got: Vec<((u8, u8), f64)> = track
            .subtype()
            .rails()
            .into_iter()
            .map(|r| {
                let len = if r.secondary {
                    track.secondary_length()
                } else {
                    track.main_length
                };
                ((r.a.min(r.b), r.a.max(r.b)), len)
            })
            .collect();
        got.sort_by_key(|&(k, _)| k);
        let mut want = vec![(pair(row[0], row[1]), 150.0), (pair(row[2], row[3]), 250.0)];
        want.sort_by_key(|&(k, _)| k);
        assert_eq!(got, want, "piece {tag}");
    }
}

#[test]
fn handles_damaged_railway_content() {
    let track = ActiveInput::simple(0, 1, 0, 0);

    let bad_pd = convert_railos_railway(
        &build_rly(&RlyParts {
            active: vec![track.clone()],
            pref_dirs: vec![PrefDirInput {
                tv: 0,
                e_link: 99,
                x_link: 4,
            }],
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert!(bad_pd.map.track_at(0, 0).is_some());
    assert_eq!(
        bad_pd.warnings,
        vec!["RailOS (0, 0): preferred direction uses unknown compass codes 99→4; dropped."]
    );

    let clash = convert_railos_railway(
        &build_rly(&RlyParts {
            active: vec![track.clone(), ActiveInput::simple(1, 2, 0, 0)],
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert_eq!(
        clash.warnings,
        vec!["RailOS (0, 0): RailOS piece 2 is on the same cell as piece 1; skipped."]
    );

    let repeat = convert_railos_railway(
        &build_rly(&RlyParts {
            active: vec![track.clone(), ActiveInput::simple(1, 1, 0, 0)],
            inactive: vec![
                InactiveInput::simple(76, 0, 0),
                InactiveInput::simple(76, 0, 0),
            ],
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert!(repeat.warnings.is_empty());

    let both_sides = convert_railos_railway(
        &build_rly(&RlyParts {
            active: vec![track.clone()],
            inactive: vec![
                InactiveInput::simple(76, 0, 0),
                InactiveInput::simple(77, 0, 0),
            ],
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert_eq!(platforms_to_string(&both_sides.map, 0, 0), "1,1");
    assert!(both_sides.warnings.is_empty());

    let unknown_tag = convert_railos_railway(
        &build_rly(&RlyParts {
            active: vec![track.clone(), ActiveInput::simple(1, 500, 1, 0)],
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert_eq!(
        unknown_tag.warnings,
        vec!["RailOS (1, 0): no equivalent for RailOS piece 500; skipped."]
    );

    let bad_inactive = convert_railos_railway(
        &build_rly(&RlyParts {
            active: vec![track.clone()],
            inactive: vec![
                InactiveInput::simple(96, 0, 0),
                InactiveInput::simple(97, 0, 0),
                InactiveInput::simple(144, 1, 0),
                InactiveInput::simple(1, 2, 0),
            ],
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert_eq!(
        bad_inactive.warnings,
        vec![
            "RailOS (0, 0): RailOS piece 96 needs an empty cell; skipped.",
            "RailOS (0, 0): RailOS piece 97 needs an empty cell; skipped.",
            "RailOS (1, 0): level crossing needs plain straight track with nothing else on it; skipped.",
            "RailOS (2, 0): no equivalent for RailOS inactive piece 1; skipped.",
        ]
    );

    let mut bad_gap = ActiveInput::simple(1, 88, 1, 0);
    bad_gap.partner = Some(0);
    let unpaired = convert_railos_railway(
        &build_rly(&RlyParts {
            active: vec![track.clone(), bad_gap],
            ..Default::default()
        }),
        &[],
    )
    .unwrap();
    assert!(
        !unpaired
            .map
            .is_linked(unpaired.map.track_id_at(1, 0).unwrap())
    );
    assert_eq!(
        unpaired.warnings,
        vec![
            "RailOS (1, 0): gap names RailOS track 0 as its partner, which is not a free gap; left unconnected."
        ]
    );

    let bad_num = build_rly(&RlyParts {
        active: vec![track],
        ..Default::default()
    })
    .replacen("\n0\n0\n", "\n1e3\n0\n", 1);
    assert!(convert_railos_railway(&bad_num, &[]).is_err());
}
