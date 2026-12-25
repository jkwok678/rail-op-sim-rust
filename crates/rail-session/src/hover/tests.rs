use rail_core::enums::{ExitType, StraightType};
use rail_core::track::{Subtype, TrackData};
use rail_sim::disruptions::{FailureKind, RepairBand};
use rail_sim::view_types::{FailureView, TrainView};

use super::*;
use crate::test_fixtures::{seg, sim_view, train_view};

const ALL: HoverSwitches = HoverSwitches {
    track_info: true,
    train_info: true,
    train_timetable: false,
};

fn map() -> RailMap {
    let mut map = RailMap::new();
    for (subtype, x) in [
        (Subtype::Straight(StraightType::StraightH), 1),
        (Subtype::Exit(ExitType::ExitLeft), 0),
    ] {
        assert!(map.add_track(TrackData::new(subtype), x, 0).is_ok());
    }
    map
}

fn hover(view: Option<&SimView>, switches: HoverSwitches, gx: i32) -> Hover {
    hover_at(&map(), view, &IndexMap::new(), switches, gx, 0)
}

fn view_with_train() -> SimView {
    SimView {
        trains: vec![TrainView {
            segs: vec![seg(1, 0, 0.0, 1.0)],
            ..train_view()
        }],
        failures: vec![FailureView {
            gx: 1,
            gy: 0,
            kind: FailureKind::Signal,
            repair: RepairBand::Unknown,
        }],
        ..sim_view()
    }
}

#[test]
fn shows_a_train_in_place_of_the_track_under_it() {
    let view = view_with_train();
    let shown = hover(Some(&view), ALL, 1);
    assert!(shown.train.is_some());
    assert!(shown.track.is_none());
    assert_eq!(
        shown.failure.as_deref(),
        Some("Signal failed. Repair time not yet known.")
    );
}

#[test]
fn shows_the_exit_in_place_of_the_track() {
    let view = sim_view();
    let shown = hover(Some(&view), ALL, 0);
    assert_eq!(shown.exit, Some(None));
    assert!(shown.track.is_none());
}

#[test]
fn follows_the_switches_but_always_reports_a_failure() {
    let view = view_with_train();
    let off = HoverSwitches {
        track_info: false,
        train_info: false,
        train_timetable: false,
    };
    let shown = hover(Some(&view), off, 1);
    assert!(shown.train.is_none() && shown.track.is_none());
    assert!(shown.failure.is_some());
    let track_only = HoverSwitches {
        track_info: true,
        ..off
    };
    assert!(hover(Some(&view), track_only, 1).track.is_some());
    assert!(hover(Some(&view), track_only, 0).exit.is_none());
}

#[test]
fn shows_track_without_a_view() {
    assert!(hover(None, ALL, 1).track.is_some());
    assert_eq!(hover(None, ALL, 5), Hover::default());
}
