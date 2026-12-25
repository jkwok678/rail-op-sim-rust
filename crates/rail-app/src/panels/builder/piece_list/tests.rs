use super::*;

/// The file each name is drawn from, as the web app maps them.
fn expected(piece: Piece) -> String {
    let camel = |name: &str, family: &str, file: &str| {
        let rest = name.strip_prefix(family).unwrap();
        let rest = match rest {
            "LEFT" => "Left",
            "RIGHT" => "Right",
            "UP" => "Up",
            "DOWN" => "Down",
            "LEFTUP" => "LeftUp",
            "RIGHTUP" => "RightUp",
            "LEFTDOWN" => "LeftDown",
            "RIGHTDOWN" => "RightDown",
            other => other,
        };
        (file.to_owned(), rest.to_owned())
    };
    match piece {
        Piece::NamedLocation => "namedLocationSet.svg".to_owned(),
        Piece::Concourse => "concourseSet.svg".to_owned(),
        Piece::LevelCrossing => "levelCrossingIcon.svg".to_owned(),
        Piece::Parapet(parapet) => {
            format!("parapet{}.svg", &parapet.as_str()["PARAPET".len()..])
        }
        Piece::Platform(side) => {
            let side = camel(side.as_str(), "", "").1;
            format!("platform{side}Set.svg")
        }
        Piece::Track(subtype, aspect) => {
            let name = subtype.as_str();
            let (file, rest) = [
                ("STRAIGHT", "straight"),
                ("DIRECTED", "direct"),
                ("TIGHTCURVE", "tightCurve"),
                ("CURVE", "curve"),
                ("LINK", "link"),
                ("EXIT", "exit"),
                ("BUFFER", "buffer"),
                ("SIGNAL", "signal"),
                ("BRIDGE", "bridge"),
                ("UNDERPASS", "underpass"),
                ("SWITCHTIGHT", "switchTight"),
                ("SWITCHSPLIT", "switchSplit"),
                ("SWITCH", "switch"),
                ("CROSSOVER", "crossover"),
                ("FLYOVER", "flyover"),
            ]
            .iter()
            .find(|(family, _)| name.starts_with(family))
            .map(|&(family, file)| camel(name, family, file))
            .unwrap();
            match subtype.kind() {
                TrackKind::Linked => format!("{file}{rest}Set.svg"),
                TrackKind::BridgeUnderpass => format!("{file}Set{rest}.svg"),
                TrackKind::Signal if aspect == SignalAspect::Shunt => {
                    format!("shunt{rest}Red.svg")
                }
                _ => format!("{file}{rest}.svg"),
            }
        }
    }
}

#[core::prelude::v1::test]
fn every_piece_is_drawn_from_its_own_file() {
    let kinds = TRACK_KINDS
        .map(PieceKind::Track)
        .into_iter()
        .chain(ELEMENT_KINDS);
    let mut checked = 0;
    for kind in kinds {
        for aspect in ASPECTS {
            for piece in pieces_of(kind, aspect) {
                assert_eq!(
                    preview_file(piece),
                    Some(expected(piece).as_str()),
                    "{piece:?}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 500, "{checked}");
}

#[core::prelude::v1::test]
fn names_a_signal_with_the_aspect_and_no_other_piece() {
    let signal = Subtype::of_kind(TrackKind::Signal)[0];
    for (aspect, name) in [
        (SignalAspect::FourAspect, "4-aspect"),
        (SignalAspect::ThreeAspect, "3-aspect"),
        (SignalAspect::TwoAspect, "2-aspect"),
        (SignalAspect::Shunt, "Shunt"),
    ] {
        assert_eq!(
            piece_name(Piece::Track(signal, aspect)),
            format!("SIGNALLEFT ({name})")
        );
        let straight = Subtype::of_kind(TrackKind::Straight)[0];
        assert_eq!(piece_name(Piece::Track(straight, aspect)), "STRAIGHTH");
    }
}
