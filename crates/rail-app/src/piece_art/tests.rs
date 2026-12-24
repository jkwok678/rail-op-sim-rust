use rail_core::track::TrackDataOptions;

use super::*;

/// What the web app's track and element layers paint for every combination, one
/// cell a line: `track SUBTYPE ASPECT platform1,platform2,crossing,named,linked`
/// as bits, or `location`, `concourse` or `parapet` and a flag or type, then the
/// files from bottom to top.
const WEB: &str = include_str!("../../tests/fixtures/web_art.txt");

fn names(art: &ArtLibrary, ids: impl IntoIterator<Item = ArtId>) -> String {
    ids.into_iter()
        .map(|id| art.name(id).unwrap())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn every_combination_shows_the_art_the_web_app_shows() {
    let art = ArtLibrary::load().unwrap();
    let pieces = PieceArt::new(&art).unwrap();
    let mut lines = Vec::new();
    for &kind in TrackKind::ALL {
        for subtype in Subtype::of_kind(kind) {
            let platformed = TrackData::new(subtype).platforms().is_some();
            let choices = |allowed: bool| if allowed { 0..2 } else { 0..1 };
            let aspects: &[i32] = if kind == TrackKind::Signal {
                &[1, 2, 3, 4]
            } else {
                &[-1]
            };
            for &aspect in aspects {
                for p1 in choices(platformed) {
                    for p2 in choices(platformed) {
                        for lc in choices(kind == TrackKind::Straight) {
                            for named in 0..2 {
                                for linked in choices(kind == TrackKind::Linked) {
                                    let data = TrackData::with_options(
                                        subtype,
                                        TrackDataOptions {
                                            platform1: p1 == 1,
                                            platform2: p2 == 1,
                                            level_crossing: lc == 1,
                                            aspect,
                                        },
                                    );
                                    let flags = PieceFlags {
                                        named: named == 1,
                                        linked: linked == 1,
                                    };
                                    let layers = pieces.track(&data, flags).layers();
                                    lines.push(format!(
                                        "track {} {aspect} {p1}{p2}{lc}{named}{linked} {}",
                                        subtype.as_str(),
                                        names(&art, layers)
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for named in 0..2 {
        let location = names(&art, [pieces.named_location(named == 1)]);
        lines.push(format!("location {named} {location}"));
        let concourse = names(&art, [pieces.concourse(named == 1)]);
        lines.push(format!("concourse {named} {concourse}"));
    }
    for &parapet in ParapetType::ALL {
        let name = names(&art, [pieces.parapet(parapet).unwrap()]);
        lines.push(format!("parapet {parapet} {name}"));
    }
    // why: a line names its own case, so the order they come in does not matter.
    lines.sort();
    let mut expected: Vec<&str> = WEB.lines().collect();
    expected.sort();
    for (ours, theirs) in lines.iter().zip(&expected) {
        assert_eq!(ours, theirs);
    }
    assert_eq!(lines.len(), expected.len());
}
