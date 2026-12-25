//! The timetable's analysis, run and read as a person does.

#![cfg(test)]

mod analysis_window;
mod common;

use std::{path::PathBuf, sync::Arc};

use analysis_window::*;
use common::frame;
use gpui_kit::{ScrollDelta, TestAppContext, point, px, test::TestWindowExt as _};
use rail_core::{
    map::RailMap,
    timetable::{
        ClashRanges, MAX_RUNS, Repeat, Timetable, analyse_timetable, create_empty_timetable,
        timetable_analysis_file,
    },
};
use serde_json::json;

#[gpui_kit::test]
fn lists_starred_rows_first_with_the_times_trains_and_platforms(cx: &mut TestAppContext) {
    let mut open = fixture(together("Beta"), cx);
    assert!(!open.has("timetable-analysis"));
    open.press("analyse-timetable");
    assert!(open.has("timetable-analysis"));
    assert_eq!(
        open.rows("occupancy"),
        [
            "* Beta 11:00 to 11:05 2 trains, 1 platform",
            "Alpha 10:00 2 trains, 2 platforms",
        ]
    );
    assert_eq!(open.said("occupancy-0-train-0"), "1A01");
    assert_eq!(open.said("occupancy-0-train-1"), "2B01 remains here");
    assert_eq!(
        open.said("analysis-note-occupancy"),
        "* more trains than platforms"
    );
}

#[gpui_kit::test]
fn a_train_opens_its_service_and_the_panel_closes(cx: &mut TestAppContext) {
    let mut open = fixture(together("Beta"), cx);
    open.press("analyse-timetable");
    assert_eq!(open.selected().0.as_deref(), Some("1A01"));
    open.press("occupancy-0-train-1");
    assert_eq!(open.selected(), (Some("2B01".to_owned()), None));
    open.press("close-analysis");
    assert!(!open.has("timetable-analysis"));
}

#[gpui_kit::test]
fn lists_arrivals_close_together_with_times_and_letters(cx: &mut TestAppContext) {
    let mut written = together("Beta");
    written.services[1].repeat = Some(rail_core::timetable::Repeat {
        interval_minutes: 1.0,
        headcode_increment: 0,
        count: 1,
    });
    let mut open = fixture(written, cx);
    open.press("analyse-timetable");
    open.minutes("arrivals", "1");
    let arrivals = open.rows("arrivals");
    assert_eq!(arrivals[0], "* Alpha 3 trains, 2 platforms", "{arrivals:?}");
    assert_eq!(open.said("arrivals-0-train-0"), "1A01");
    assert_eq!(open.said("arrivals-0-train-0-time"), "10:00 A");
    assert_eq!(open.said("arrivals-0-train-1"), "2B01");
    assert_eq!(open.said("arrivals-0-train-2"), "2B01 (repeat 1)");
    assert_eq!(open.said("arrivals-0-train-2-time"), "10:01 A");
    open.press("arrivals-0-train-1");
    assert_eq!(open.selected().0.as_deref(), Some("2B01"));
}

#[gpui_kit::test]
fn runs_again_when_the_minutes_change_and_keeps_them_once_closed(cx: &mut TestAppContext) {
    let written = timetable(&[
        service(
            "1A01",
            &[enters("09:00", 0, 1), arrives("Beta", "10:00"), stays()],
        ),
        service(
            "2B01",
            &[enters("09:10", 0, 1), arrives("Beta", "10:02"), stays()],
        ),
    ]);
    let mut open = fixture(written, cx);
    open.press("analyse-timetable");
    assert!(open.rows("arrivals").is_empty());
    assert_eq!(open.said("analysis-note-arrivals"), "Nothing to report");

    open.minutes("arrivals", "3");
    assert_eq!(open.rows("arrivals"), ["* Beta 2 trains, 1 platform"]);
    assert!(!open.has("analysis-stale"));

    for text in ["", "100", "1.5", "-1"] {
        open.minutes("arrivals", text);
        assert_eq!(
            open.said("analysis-arrivals-minutes"),
            "Arrivals close together: minutes apart, invalid",
            "{text:?}"
        );
        assert_eq!(open.rows("arrivals").len(), 1);
        assert!(!open.has("analysis-stale"));
    }

    open.press("analysis-arrivals-minutes");
    open.press("analysis-note-arrivals");
    assert_eq!(
        open.said("analysis-arrivals-minutes"),
        "Arrivals close together: minutes apart"
    );

    open.press("close-analysis");
    open.press("analyse-timetable");
    assert_eq!(open.rows("arrivals").len(), 1);
    assert_eq!(
        open.said("analysis-arrivals-minutes"),
        "Arrivals close together: minutes apart"
    );
}

#[gpui_kit::test]
fn saves_the_results_but_not_once_they_are_out_of_date(cx: &mut TestAppContext) {
    let mut written = together("Beta");
    written.title = Some("Sunday".to_owned());
    let expected = timetable_analysis_file(
        &analyse_timetable(&written, &railway("Beta"), ClashRanges::default()),
        &written,
    );
    let mut open = fixture(written, cx);
    open.press("analyse-timetable");
    open.press("save-analysis");
    let saved = open.saved();
    assert_eq!(saved.len(), 1);
    assert!(
        saved[0].0.starts_with("Conflict Analysis "),
        "{}",
        saved[0].0
    );
    assert!(saved[0].0.ends_with("; Sunday.csv"), "{}", saved[0].0);
    assert_eq!(saved[0].1, expected);

    open.change(|timetable, map| timetable.set_title("Monday", Some(map)));
    let (disabled, why) = open.disabled("save-analysis");
    assert!(disabled);
    assert!(why.contains("run it again first"), "{why}");
    open.press("save-analysis");
    assert_eq!(open.saved().len(), 1);
}

#[gpui_kit::test]
fn words_each_direction_finding_as_a_hint_and_opens_its_action(cx: &mut TestAppContext) {
    let written = timetable(&[
        service("1A01", &[enters("09:00", 5, 6), stays()]),
        service(
            "2B01",
            &[
                enters("09:10", 0, 1),
                calls("Alpha", "10:00", "10:00"),
                json!({ "kind": "changeDirection", "time": t("10:00") }),
                arrives("Beta", "11:00"),
                stays(),
            ],
        ),
    ]);
    let mut open = fixture(written, cx);
    open.press("analyse-timetable");
    assert_eq!(
        open.rows("directions"),
        [
            "1A01 at Gamma may start facing buffers",
            "2B01 at Alpha change of direction may not be needed",
        ]
    );
    open.press("directions-1-open");
    assert_eq!(open.selected(), (Some("2B01".to_owned()), Some(2)));
}

#[gpui_kit::test]
fn says_when_there_is_nothing_to_report(cx: &mut TestAppContext) {
    let written = timetable(&[service(
        "1A01",
        &[enters("09:00", 0, 1), arrives("Beta", "10:00"), stays()],
    )]);
    let mut open = fixture(written, cx);
    open.press("analyse-timetable");
    for section in ["occupancy", "arrivals", "departures", "directions"] {
        assert_eq!(
            open.said(&format!("analysis-note-{section}")),
            "Nothing to report"
        );
        assert!(open.rows(section).is_empty());
    }
}

#[gpui_kit::test]
fn is_out_of_date_once_the_timetable_or_the_railway_changes(cx: &mut TestAppContext) {
    let mut open = fixture(together("Beta"), cx);
    open.press("analyse-timetable");
    assert!(!open.has("analysis-stale"));

    open.change(|timetable, map| timetable.set_title("Sunday", Some(map)));
    assert!(open.said("analysis-stale").starts_with("Out of date"));
    open.press("analyse-again");
    assert!(!open.has("analysis-stale"));

    open.reload_railway(railway("Beta"));
    assert!(open.has("analysis-stale"));
}

#[gpui_kit::test]
fn does_not_run_and_says_why(cx: &mut TestAppContext) {
    let mut open = open(RailMap::new(), together("Beta"), (544., 800.), cx);
    let (disabled, why) = open.disabled("analyse-timetable");
    assert!(disabled);
    assert_eq!(why, "Analyse timetable. Build a railway first.");
    open.press("analyse-timetable");
    assert!(!open.has("timetable-analysis"));

    open.reload_railway(railway("Beta"));
    assert_eq!(
        open.disabled("analyse-timetable"),
        (false, String::from("Analyse timetable"))
    );
    open.change(|timetable, map| {
        timetable.load(Arc::new(create_empty_timetable(0.0)), Some(map));
    });
    let (disabled, why) = open.disabled("analyse-timetable");
    assert!(disabled);
    assert_eq!(why, "Analyse timetable. Write a timetable first.");
    open.press("analyse-timetable");
    assert!(!open.has("timetable-analysis"));
}

#[gpui_kit::test]
fn an_open_analysis_will_not_run_again_over_too_many_runs(cx: &mut TestAppContext) {
    let mut open = fixture(together("Beta"), cx);
    open.press("analyse-timetable");
    let repeat = |count| Repeat {
        interval_minutes: 5.,
        headcode_increment: 0,
        count,
    };
    // why: with the other service, one run more than the limit.
    let count = MAX_RUNS as i64 - 1;
    open.change(|timetable, map| timetable.set_repeat("1A01", Some(repeat(count)), Some(map)));
    let (disabled, why) = open.disabled("analyse-again");
    assert!(disabled);
    assert_eq!(
        why,
        "Analyse timetable. The timetable has more than 20,000 runs in all."
    );
    open.press("analyse-again");
    open.minutes("arrivals", "5");
    assert!(open.has("analysis-stale"));
    open.press("save-analysis");
    assert!(open.saved().is_empty());

    open.change(|timetable, map| timetable.set_repeat("1A01", Some(repeat(1)), Some(map)));
    assert!(!open.disabled("analyse-again").0);
}

#[gpui_kit::test]
fn stays_out_of_date_when_the_minutes_changed_while_it_could_not_run(cx: &mut TestAppContext) {
    let mut open = fixture(together("Beta"), cx);
    open.press("analyse-timetable");
    open.change(|timetable, map| timetable.set_title("Sunday", Some(map)));
    open.reload_railway(RailMap::new());
    open.minutes("arrivals", "5");
    open.change(|timetable, map| timetable.undo(Some(map)));
    open.reload_railway(railway("Beta"));
    assert!(open.has("analysis-stale"));
    open.press("save-analysis");
    assert!(open.saved().is_empty());
    open.press("analyse-again");
    assert!(!open.has("analysis-stale"));
}

#[gpui_kit::test]
fn closes_when_another_timetable_is_loaded_but_not_when_this_one_is_edited(
    cx: &mut TestAppContext,
) {
    let mut open = fixture(together("Beta"), cx);
    open.press("analyse-timetable");
    open.change(|timetable, map| timetable.remove_service("2B01", Some(map), None));
    assert!(open.has("timetable-analysis"));
    let before = open.selected();
    open.press("occupancy-0-train-1");
    assert_eq!(open.selected(), before);
    open.change(|timetable, map| timetable.load(Arc::new(together("Beta")), Some(map)));
    assert!(!open.has("timetable-analysis"));
}

#[gpui_kit::test]
fn long_place_names_do_not_push_anything_out(cx: &mut TestAppContext) {
    let long = "Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch ".repeat(3);
    let long = long.trim();
    let mut open = open(railway(long), together(long), (544., 2000.), cx);
    open.press("analyse-timetable");
    assert!(open.said("occupancy-0").contains(long));
    for id in [
        "analyse-timetable",
        "save-analysis",
        "close-analysis",
        "occupancy-0",
        "arrivals-0",
        "departures-0",
    ] {
        let id = leaked(id);
        let right = open.cx.update(|window, _| window.find(id).bounds().right());
        assert!(right <= px(544.), "{id} reaches {right:?}");
    }
    open.change(|timetable, map| timetable.set_title("Sunday", Some(map)));
    let right = open
        .cx
        .update(|window, _| window.find("analyse-again").bounds().right());
    assert!(right <= px(544.), "{right:?}");
}

#[gpui_kit::test]
fn lea_valley_scrolls_in_two_fifths_and_builds_only_the_rows_in_view(cx: &mut TestAppContext) {
    let data = |file: &str| {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../test-data")
            .join(file);
        std::fs::read_to_string(path).unwrap()
    };
    let map = RailMap::from_yaml(&data("Lea Valley.railway.yaml")).unwrap();
    let written = Timetable::from_yaml(&data("Lea Valley Lines 2022.timetable.yaml")).unwrap();
    let found = analyse_timetable(&written, &map, ClashRanges::default());
    assert!(found.occupancy.len() > 100, "{}", found.occupancy.len());

    let mut open = open(map, written, (544., 900.), cx);
    open.press("analyse-timetable");
    assert!(open.has("timetable-analysis"));
    let height = open
        .cx
        .update(|window, _| window.find("timetable-analysis").bounds().size.height);
    assert!(height > px(300.) && height <= px(360.), "{height:?}");
    let built = open.rows("occupancy").len();
    assert!(built > 0 && built < 60, "{built}");

    open.cx.update(|window, cx| {
        let down = ScrollDelta::Pixels(point(px(0.), px(-3000.)));
        window.scroll("timetable-analysis", down, cx);
    });
    frame(open.cx);
    assert!(!open.has("occupancy-0"));
}
