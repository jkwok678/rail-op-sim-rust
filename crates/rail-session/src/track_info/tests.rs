use rail_core::enums::{CrossoverType, FlyoverType, SignalType, StraightType, SwitchType};
use rail_core::track::{SignalAspect, Subtype, Track, TrackData};

use super::*;

fn make(subtype: Subtype) -> Track {
    Track::new(TrackData::new(subtype), 0, 0)
}

fn straight() -> Track {
    make(Subtype::Straight(StraightType::StraightH))
}

#[test]
fn reports_the_kind_in_the_palettes_words() {
    let mut track = straight();
    track.main_speed = 120.0;
    track.main_length = 75.0;
    let info = build_track_info(&track);
    assert_eq!(track_title(&info), "Straight · SH");
    assert_eq!(info.main_line(3, 4), "(3, 4) · 120 km/h · 75 m");
    assert_eq!(info.secondary_line(), None);
    assert_eq!(info.aspect_label, None);
}

#[test]
fn reports_the_second_path_on_a_switch() {
    let mut track = make(Subtype::Switch(SwitchType::Switch1));
    track.main_speed = 120.0;
    track.main_length = 75.0;
    track.set_secondary_speed(40.0);
    track.set_secondary_length(60.0);
    let info = build_track_info(&track);
    assert_eq!(info.main_line(0, 0), "(0, 0) · Main 120 km/h · 75 m");
    assert_eq!(
        info.secondary_line().as_deref(),
        Some("Secondary 40 km/h · 60 m")
    );
}

#[test]
fn reports_the_second_path_on_crossovers_and_flyovers() {
    for subtype in [
        Subtype::Crossover(CrossoverType::Crossover1),
        Subtype::Flyover(FlyoverType::Flyover1),
    ] {
        let info = build_track_info(&make(subtype));
        assert!(info.secondary_line().is_some(), "{subtype:?}");
    }
}

#[test]
fn tells_signals_of_one_subtype_apart_by_aspect() {
    let titles = [SignalAspect::FourAspect, SignalAspect::Shunt].map(|aspect| {
        let mut track = make(Subtype::Signal(SignalType::SignalLeft));
        track.set_aspect(aspect);
        build_track_info(&track)
    });
    let [four, shunt] = titles;
    assert_eq!(four.subtype_code, shunt.subtype_code);
    assert!(track_title(&four).ends_with(" · 4-aspect"));
    assert!(track_title(&shunt).ends_with(" · Shunt"));
}

#[test]
fn says_when_no_direction_is_set() {
    assert_eq!(direction_label(&straight()), "Not set");
}

#[test]
fn shows_which_way_a_one_way_track_runs() {
    let mut track = straight();
    track.add_preferred_direction(3, 5);
    assert_eq!(direction_label(&track), "left → right");
}

#[test]
fn shows_a_two_way_track_once() {
    let mut track = make(Subtype::Straight(StraightType::StraightV));
    track.add_preferred_direction(1, 7);
    track.add_preferred_direction(7, 1);
    assert_eq!(direction_label(&track), "up ↔ down");
}

#[test]
fn lists_each_route_of_a_switch() {
    let mut track = make(Subtype::Switch(SwitchType::Switch1));
    for entry in 0..=8 {
        for exit in 0..entry {
            track.add_preferred_direction(entry, exit);
        }
    }
    let label = direction_label(&track);
    assert_eq!(
        label.split(", ").count(),
        track.preferred_directions().len()
    );
}
