use super::*;
use crate::enums::{
    BufferType, CrossoverType, CurvedType, DirectedType, LinkedType, ParapetType, SignalType,
    StraightType, SwitchType,
};

fn data(kind: &str, subtype: &str) -> TrackData {
    TrackData::new(Subtype::parse(kind, subtype).unwrap())
}

fn track(kind: &str, subtype: &str) -> Track {
    Track::new(data(kind, subtype), 0, 0)
}

fn curve() -> Track {
    track("curved", "CURVE1")
}

fn straight() -> Track {
    track("straight", "STRAIGHTH")
}

fn points() -> Track {
    track("switch", "SWITCH1")
}

fn links(track: &Track) -> Vec<u8> {
    (0..=u8::MAX).filter(|&link| track.has_link(link)).collect()
}

fn pieces() -> Vec<Subtype> {
    TrackKind::ALL
        .iter()
        .flat_map(|&kind| Subtype::of_kind(kind))
        .collect()
}

#[test]
fn takes_its_location_and_defaults() {
    let t = Track::new(data("curved", "CURVE1"), 5, -10);
    assert_eq!((t.x, t.y), (5, -10));
    assert_eq!((t.main_speed, t.main_length), (200.0, 100.0));
    assert_eq!((t.secondary_speed(), t.secondary_length()), (-1.0, -1.0));
    assert_eq!(links(&t), [5, 6]);
}

#[test]
fn gives_two_path_kinds_a_secondary_speed_and_length() {
    for t in [points(), track("crossover", "CROSSOVER1")] {
        assert_eq!((t.secondary_speed(), t.secondary_length()), (200.0, 100.0));
    }
}

#[test]
fn ignores_a_secondary_speed_on_a_single_path() {
    let mut t = curve();
    t.set_secondary_speed(40.0);
    t.set_secondary_length(40.0);
    assert_eq!((t.secondary_speed(), t.secondary_length()), (-1.0, -1.0));
}

#[test]
fn builds_its_links_from_the_subtype() {
    assert_eq!(links(&straight()), [3, 5]);
    assert_eq!(links(&track("linked", "LINKRIGHTDOWN")), [0]);
    assert_eq!(links(&track("crossover", "CROSSOVER2")), [0, 2, 6, 8]);
}

#[test]
fn sets_platforms_only_where_a_kind_allows_them() {
    let mut t = straight();
    assert!(!t.has_platform());
    t.set_platform2(true);
    assert_eq!((t.platform1(), t.platform2()), (false, true));
    t.set_platform1(true);
    assert_eq!((t.platform1(), t.platform2()), (true, true));
    assert!(t.has_platform());

    let mut t = curve();
    t.set_platform1(true);
    assert!(!t.has_platform());
}

#[test]
fn adds_and_removes_a_level_crossing() {
    let mut t = straight();
    t.add_level_crossing();
    assert!(t.has_level_crossing());
    t.remove_level_crossing();
    assert!(!t.has_level_crossing());

    let mut t = curve();
    t.add_level_crossing();
    assert!(!t.has_level_crossing());
}

#[test]
fn keeps_an_aspect_only_on_a_signal() {
    let mut signal = track("signal", "SIGNALLEFT");
    assert_eq!(signal.aspect(), Some(4));
    signal.set_aspect(SignalAspect::Shunt);
    assert_eq!(signal.aspect(), Some(1));

    let mut t = straight();
    t.set_aspect(SignalAspect::Shunt);
    assert_eq!(t.aspect(), None);
}

#[test]
fn applies_the_options_a_kind_can_have() {
    let options = TrackDataOptions {
        aspect: 2,
        platform1: true,
        ..TrackDataOptions::default()
    };
    let subtype = Subtype::Signal(SignalType::SignalLeft);
    assert_eq!(
        TrackData::with_options(subtype, options),
        TrackData::Signal {
            subtype: SignalType::SignalLeft,
            aspect: 2,
            platform1: true,
            platform2: false,
        }
    );
    for subtype in pieces() {
        let data = TrackData::new(subtype);
        assert_eq!(data.subtype(), subtype);
        assert_eq!(data.options(), TrackDataOptions::default());
        assert_eq!(data.platforms().is_some(), data.kind().supports_platforms());
    }
}

#[test]
fn says_what_is_wrong_with_an_unknown_piece() {
    assert_eq!(
        Subtype::parse("nope", "X").unwrap_err().to_string(),
        "Unknown track kind: nope"
    );
    assert_eq!(
        Subtype::parse("curved", "STRAIGHTH")
            .unwrap_err()
            .to_string(),
        "Invalid subtype \"STRAIGHTH\" for track kind \"curved\". Ensure the subtype matches the kind."
    );
}

#[test]
fn writes_track_data_as_the_file_has_it() {
    let written = [
        (
            data("straight", "STRAIGHTH"),
            r#"{"kind":"straight","subtype":"STRAIGHTH","platform1":false,"platform2":false,"levelCrossing":false}"#,
        ),
        (
            data("signal", "SIGNALDOWN"),
            r#"{"kind":"signal","subtype":"SIGNALDOWN","aspect":4,"platform1":false,"platform2":false}"#,
        ),
        (
            data("bridgeUnderpass", "UNDERPASS2"),
            r#"{"kind":"bridgeUnderpass","subtype":"UNDERPASS2","platform1":false,"platform2":false}"#,
        ),
    ];
    for (data, text) in written {
        assert_eq!(serde_json::to_string(&data).unwrap(), text);
    }
    for subtype in pieces() {
        let data = TrackData::new(subtype);
        let text = serde_json::to_string(&data).unwrap();
        assert_eq!(serde_json::from_str::<TrackData>(&text).unwrap(), data);
    }
}

#[test]
fn reads_past_unknown_fields_but_not_wrong_ones() {
    let read = |text| serde_json::from_str::<TrackData>(text);
    assert_eq!(
        read(r#"{"extra":1,"subtype":"CURVE1","kind":"curved","platform1":true}"#).unwrap(),
        data("curved", "CURVE1")
    );
    assert!(read(r#"{"kind":"curved","subtype":"STRAIGHTH"}"#).is_err());
    assert!(read(r#"{"kind":"buffer","subtype":"BUFFERLEFT"}"#).is_err());
}

#[test]
fn tints_by_what_differs_from_the_defaults() {
    assert_eq!(track_color_state(&curve()), TrackColorState::Default);
    assert_eq!(track_color_state(&points()), TrackColorState::Default);

    let mut t = curve();
    t.main_speed = 120.0;
    assert_eq!(track_color_state(&t), TrackColorState::Speed);

    let mut t = curve();
    t.main_length = 250.0;
    assert_eq!(track_color_state(&t), TrackColorState::Length);
    t.main_speed = 120.0;
    assert_eq!(track_color_state(&t), TrackColorState::Both);

    let mut t = points();
    t.set_secondary_speed(40.0);
    assert_eq!(track_color_state(&t), TrackColorState::Speed);

    let mut t = points();
    t.set_secondary_length(250.0);
    assert_eq!(track_color_state(&t), TrackColorState::Length);
    t.main_speed = 120.0;
    assert_eq!(track_color_state(&t), TrackColorState::Both);
    t.restore_defaults();
    assert_eq!(track_color_state(&t), TrackColorState::Default);
    assert_eq!((t.secondary_speed(), t.secondary_length()), (200.0, 100.0));
}

#[test]
fn labels_every_kind_for_the_interface() {
    let mut seen = Vec::new();
    for &kind in TrackKind::ALL {
        let short = kind.short_label();
        assert_ne!(short, kind.label());
        assert!(!short.ends_with("Track"));
        assert!(!seen.contains(&short));
        seen.push(short);
        assert!(short.starts_with(|c: char| c.is_uppercase()));
        assert!(kind.phrase().starts_with(|c: char| c.is_lowercase()));
    }
}

#[test]
fn labels_each_aspect() {
    for (aspect, label) in [
        (4, "4-aspect"),
        (3, "3-aspect"),
        (2, "2-aspect"),
        (1, "Shunt"),
        (7, "7-aspect"),
    ] {
        assert_eq!(aspect_to_label(aspect), label);
        assert_eq!(
            subtype_with_aspect("SIGNALLEFT", Some(aspect)),
            format!("SIGNALLEFT ({label})")
        );
    }
    assert_eq!(subtype_with_aspect("STRAIGHTH", None), "STRAIGHTH");
}

fn rails(subtype: Subtype) -> Vec<(u8, u8, bool)> {
    subtype
        .rails()
        .iter()
        .map(|r| (r.a, r.b, r.secondary))
        .collect()
}

#[test]
fn picks_the_main_rail() {
    assert_eq!(rails(straight().subtype()), [(3, 5, false)]);
    assert!(rails(Subtype::Buffer(BufferType::BufferLeft)).is_empty());
    assert_eq!(rails(points().subtype()), [(2, 3, true), (3, 5, false)]);
    assert_eq!(
        rails(Subtype::Crossover(CrossoverType::Crossover1)),
        [(1, 7, false), (3, 5, true)]
    );
    let split: Vec<_> = rails(Subtype::Switch(SwitchType::SwitchSplit1))
        .iter()
        .map(|&(a, b, _)| (a, b))
        .collect();
    assert_eq!(split, [(2, 3), (3, 8)]);
    for &switch in SwitchType::ALL {
        let rails = rails(Subtype::Switch(switch));
        assert_eq!(rails.len(), 2, "{switch}");
        assert_eq!(rails.iter().filter(|r| r.2).count(), 1, "{switch}");
    }
}

#[test]
fn only_signals_face_an_exit() {
    assert_eq!(
        Subtype::Signal(SignalType::SignalLeftDown).signal_facing_exit(),
        Some(6)
    );
    assert_eq!(
        Subtype::Straight(StraightType::StraightH).signal_facing_exit(),
        None
    );
}

#[test]
fn accepts_preferred_directions_along_active_links_once() {
    let mut t = straight();
    assert!(!t.has_preferred_direction());
    assert!(!t.add_preferred_direction(1, 5));
    assert!(t.add_preferred_direction(3, 5));
    assert!(!t.add_preferred_direction(3, 5));
    assert_eq!(
        t.preferred_directions(),
        [PreferredDirection { entry: 3, exit: 5 }]
    );
}

#[test]
fn refuses_links_off_the_grid() {
    let mut t = track("buffer", "BUFFERLEFT");
    for link in [4, 9, 16, 255] {
        assert!(!t.has_link(link));
        assert!(!t.add_preferred_direction(link, 5));
        assert!(!t.add_preferred_direction(5, link));
        assert!(!t.is_terminus_dead_end(link));
    }
}

#[test]
fn lets_a_route_end_opposite_a_lone_link_but_not_at_a_fork() {
    let mut buffer = track("buffer", "BUFFERLEFT");
    assert!(buffer.is_terminus_dead_end(3));
    assert!(buffer.add_preferred_direction(5, 3));
    assert!(!straight().is_terminus_dead_end(3));
}

#[test]
fn respects_a_one_way_arrow() {
    let mut t = track("directed", "DIRECTEDLEFT");
    assert!(!t.add_preferred_direction(3, 5));
    assert!(t.add_preferred_direction(5, 3));
    assert!(is_traversable_link_pair(
        Subtype::Directed(DirectedType::DirectedLeft),
        3,
        5,
        false
    ));
}

#[test]
fn judges_directionality_route_by_route() {
    let mut t = track("crossover", "CROSSOVER1");
    assert_eq!(t.directionality(), TrackDirectionality::None);
    assert!(t.add_preferred_direction(3, 5));
    assert_eq!(t.directionality(), TrackDirectionality::OneWay);
    assert!(t.add_preferred_direction(5, 3));
    assert_eq!(t.directionality(), TrackDirectionality::Bidirectional);
    assert!(t.is_bidirectional());
    assert!(t.add_preferred_direction(1, 7));
    assert_eq!(t.directionality(), TrackDirectionality::Mixed);
    assert!(t.is_direction_mirrored(PreferredDirection { entry: 3, exit: 5 }));
    assert!(!t.is_direction_mirrored(PreferredDirection { entry: 1, exit: 7 }));
}

#[test]
fn removes_only_the_exact_pair_and_keeps_the_order() {
    let mut t = track("crossover", "CROSSOVER1");
    t.add_preferred_direction(3, 5);
    t.add_preferred_direction(1, 7);
    t.add_preferred_direction(5, 3);
    assert!(!t.remove_preferred_direction(7, 1));
    assert!(t.remove_preferred_direction(1, 7));
    assert_eq!(
        t.preferred_directions(),
        [
            PreferredDirection { entry: 3, exit: 5 },
            PreferredDirection { entry: 5, exit: 3 }
        ]
    );
    t.restore_defaults();
    assert!(t.has_preferred_direction());
    t.clear_preferred_directions();
    assert!(!t.has_preferred_direction());
}

const LOOPS: [&[Turn]; 6] = [
    &[Turn::Mirror, Turn::Mirror],
    &[Turn::Flip, Turn::Flip],
    &[Turn::Half, Turn::Half],
    &[Turn::Right, Turn::Right, Turn::Right, Turn::Right],
    &[Turn::Right, Turn::Left],
    &[Turn::Left, Turn::Right],
];

const HALVES: [&[Turn]; 3] = [
    &[Turn::Mirror, Turn::Flip],
    &[Turn::Right, Turn::Right],
    &[Turn::Left, Turn::Left],
];

/// why: only faces the piece really has, as adding a platform would never set the others.
fn pieces_with_platforms() -> Vec<TrackData> {
    let mut all = Vec::new();
    for subtype in pieces() {
        match subtype.platform_slots() {
            Some(slots) if subtype.kind().supports_platforms() => {
                for first in [false, true] {
                    for second in [false, true] {
                        let options = TrackDataOptions {
                            platform1: first && slots.platform1.is_some(),
                            platform2: second && slots.platform2.is_some(),
                            ..TrackDataOptions::default()
                        };
                        all.push(TrackData::with_options(subtype, options));
                    }
                }
            }
            _ => all.push(TrackData::new(subtype)),
        }
    }
    all
}

fn turn_all(data: TrackData, turns: &[Turn]) -> TrackData {
    turns.iter().fold(data, |d, &turn| turn_track(d, turn).data)
}

fn turned_links(links: &[u8], turn: Turn) -> Vec<u8> {
    let mut turned: Vec<_> = links.iter().map(|&l| turn_link(l, turn)).collect();
    turned.sort();
    turned
}

#[test]
fn gives_every_piece_one_turned_piece_of_its_kind() {
    for &turn in Turn::ALL {
        let mut seen = Vec::new();
        for piece in pieces() {
            let TurnedTrack { data, swaps_rails } = turn_track(TrackData::new(piece), turn);
            let turned = data.subtype();
            assert_eq!(turned.kind(), piece.kind());
            assert!(!seen.contains(&turned), "{turned:?} twice for {turn}");
            seen.push(turned);
            assert_eq!(turned.links(), turned_links(piece.links(), turn));

            let mut expected: Vec<_> = piece
                .rails()
                .iter()
                .map(|r| (turned_links(&[r.a, r.b], turn), r.secondary != swaps_rails))
                .collect();
            let mut actual: Vec<_> = turned
                .rails()
                .iter()
                .map(|r| (vec![r.a, r.b], r.secondary))
                .collect();
            expected.sort();
            actual.sort();
            assert_eq!(actual, expected, "{piece:?} {turn}");

            assert_eq!(
                turned.signal_facing_exit(),
                piece.signal_facing_exit().map(|l| turn_link(l, turn))
            );
            assert_eq!(
                turned.directed_flow(),
                piece.directed_flow().map(|f| DirectedFlow {
                    entry: turn_link(f.entry, turn),
                    exit: turn_link(f.exit, turn),
                })
            );
            if let Some(top) = piece.flyover_top_links() {
                let kept = turned.flyover_top_links().unwrap();
                let mut kept = kept.to_vec();
                kept.sort();
                assert_eq!(kept, turned_links(&top, turn));
            }
        }
    }
}

#[test]
fn gives_back_every_piece_after_a_loop_of_turns() {
    for turns in LOOPS {
        for piece in pieces_with_platforms() {
            assert_eq!(turn_all(piece, turns), piece, "{turns:?}");
        }
    }
}

#[test]
fn makes_a_half_turn_of_two_turns() {
    for turns in HALVES {
        for piece in pieces_with_platforms() {
            assert_eq!(
                turn_all(piece, turns),
                turn_all(piece, &[Turn::Half]),
                "{turns:?}"
            );
        }
    }
}

#[test]
fn swaps_the_rails_of_crossovers_flyovers_and_split_points_only() {
    let mut swapping = Vec::new();
    for piece in pieces() {
        if Turn::ALL
            .iter()
            .any(|&t| turn_track(TrackData::new(piece), t).swaps_rails)
        {
            let family = piece
                .as_str()
                .trim_end_matches(|c: char| c.is_ascii_digit());
            if !swapping.contains(&family) {
                swapping.push(family);
            }
        }
    }
    swapping.sort();
    assert_eq!(swapping, ["CROSSOVER", "FLYOVER", "SWITCHSPLIT"]);
}

#[test]
fn moves_the_platform_above_a_track() {
    let above = TrackDataOptions {
        platform1: true,
        ..TrackDataOptions::default()
    };
    let above = TrackData::with_options(straight().subtype(), above);
    for (turn, expected) in [
        (Turn::Mirror, (true, false)),
        (Turn::Flip, (false, true)),
        (Turn::Right, (false, true)),
        (Turn::Left, (true, false)),
        (Turn::Half, (false, true)),
    ] {
        assert_eq!(
            turn_track(above, turn).data.platforms(),
            Some(expected),
            "{turn}"
        );
    }
}

#[test]
fn keeps_a_level_crossing_an_aspect_and_an_unplaced_platform() {
    let options = TrackDataOptions {
        level_crossing: true,
        aspect: 2,
        platform1: true,
        ..TrackDataOptions::default()
    };
    let turned = |subtype, turn| turn_track(TrackData::with_options(subtype, options), turn).data;

    assert!(
        turned(straight().subtype(), Turn::Right)
            .options()
            .level_crossing
    );
    let signal = turned(Subtype::Signal(SignalType::SignalLeft), Turn::Right);
    assert_eq!(signal.subtype(), Subtype::Signal(SignalType::SignalUp));
    assert_eq!(signal.options().aspect, 2);
    let diagonal = Subtype::Straight(StraightType::StraightLeftUp);
    assert_eq!(
        turned(diagonal, Turn::Half),
        TrackData::with_options(diagonal, options)
    );
}

#[test]
fn turns_parapets_back_and_forth() {
    let turn_all = |start, turns: &[Turn]| turns.iter().fold(start, |p, &t| turn_parapet(p, t));
    for &parapet in ParapetType::ALL {
        for turns in LOOPS {
            assert_eq!(turn_all(parapet, turns), parapet, "{turns:?}");
        }
        for turns in HALVES {
            assert_eq!(
                turn_all(parapet, turns),
                turn_parapet(parapet, Turn::Half),
                "{turns:?}"
            );
        }
    }
    for &turn in Turn::ALL {
        let mut turned: Vec<_> = ParapetType::ALL
            .iter()
            .map(|&p| turn_parapet(p, turn).as_str())
            .collect();
        turned.sort();
        turned.dedup();
        assert_eq!(turned.len(), ParapetType::ALL.len(), "{turn}");
    }
}

#[test]
fn names_a_location_only_where_allowed() {
    assert!(straight().subtype().can_add_named_location());
    assert!(!Subtype::Curved(CurvedType::TightCurve1).can_add_named_location());
    assert!(!Subtype::Linked(LinkedType::LinkLeft).can_add_named_location());
}
