//! The whole feature against a real railway: two services built through the editor,
//! then broken the way a user would, by editing the map underneath.

use rail_core::{
    elements::{Font, Text},
    enums::{ExitType, Platform, StraightType},
    map::{NamedRef, RailMap, TextId, connectivity::set_preferred_directions_along_path},
    timetable::{TimetableIssue, create_default_train_spec},
    track::{Subtype, TrackData},
};

use super::*;

/// An exit at (-1, 0) to an exit at (5, 0), with Ashfield at (1, 0) and Barton at (3, 0).
/// Gives Barton's name too.
fn railway() -> (RailMap, TextId) {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    let mut put = |subtype, gx| {
        map.add_track(TrackData::new(subtype), gx, 0).unwrap();
    };
    put(Subtype::Exit(ExitType::ExitLeft), -1);
    for gx in 0..=4 {
        put(Subtype::Straight(StraightType::StraightH), gx);
    }
    put(Subtype::Exit(ExitType::ExitRight), 5);
    let mut name = |gx: i32, name| {
        map.add_platform(Platform::Up, gx, 0);
        let font = Font::new("sans-serif", 12.0);
        let text = map.add_text(Text::new(f64::from(gx), 0.0, name, font));
        let id = map.track_id_at(gx, 0).unwrap();
        assert!(map.set_name(NamedRef::Track(id), Some(text)));
        text
    };
    name(1, "Ashfield");
    let barton = name(3, "Barton");
    // why: directions both ways are the last thing the completeness gate wants before the editor opens.
    let left = map.track_id_at(-1, 0).unwrap();
    let right = map.track_id_at(5, 0).unwrap();
    set_preferred_directions_along_path(&mut map, left, right).unwrap();
    set_preferred_directions_along_path(&mut map, right, left).unwrap();
    (map, barton)
}

/// `1A01` out to Barton, handing its train to `2B01`, which leaves the map.
fn two_services_on(map: &RailMap) -> TimetableEditor {
    let mut editor = TimetableEditor::default();
    editor.load(Arc::new(create_empty_timetable(t("05:00"))), Some(map));
    let map = Some(map);
    let add = |editor: &mut TimetableEditor, reference: &str, values: Vec<Value>| {
        for value in values {
            editor.add_action(reference, action(value), map, None);
        }
    };
    editor.add_service(map, Some("1A01"));
    editor.set_description("1A01", "Ashfield to Barton", map);
    editor.set_train("1A01", Some(create_default_train_spec()), map);
    add(
        &mut editor,
        "1A01",
        vec![
            json!({ "kind": "startNew", "time": t("05:55"),
                "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } }),
            json!({ "kind": "stop", "location": "Ashfield", "depart": t("06:00") }),
            json!({ "kind": "stop", "location": "Barton",
                "arrive": t("06:10"), "depart": t("06:12") }),
            json!({ "kind": "finishNewService", "time": t("06:12"), "nextRef": "2B01" }),
        ],
    );
    editor.add_service(map, Some("2B01"));
    add(
        &mut editor,
        "2B01",
        vec![
            json!({ "kind": "startNewService", "time": t("06:12"), "fromRef": "1A01" }),
            json!({ "kind": "stop", "location": "Barton",
                "arrive": t("06:15"), "depart": t("06:16") }),
            json!({ "kind": "finishExit", "time": t("06:30"), "exits": [{ "gx": 5, "gy": 0 }] }),
        ],
    );
    editor
}

fn with_code(editor: &TimetableEditor, code: IssueCode) -> Vec<&TimetableIssue> {
    editor.issues().iter().filter(|i| i.code == code).collect()
}

#[test]
fn accepts_two_services_that_hand_a_train_over_and_leave_the_map() {
    let (map, _) = railway();
    assert_eq!(two_services_on(&map).issues(), []);
}

#[test]
fn reports_the_dangling_hand_over_when_the_successor_is_deleted() {
    let (map, _) = railway();
    let mut editor = two_services_on(&map);
    editor.remove_service("2B01", Some(&map), None);
    let issue = with_code(&editor, IssueCode::UnknownServiceRef)[0];
    assert_eq!(issue.service_ref.as_deref(), Some("1A01"));
    assert_eq!(issue.action_index, Some(3));
}

#[test]
fn reports_both_services_when_a_platform_is_renamed_on_the_map() {
    let (mut map, barton) = railway();
    let mut editor = two_services_on(&map);
    let before = editor.timetable().clone();
    assert!(map.edit_text(barton, |text| text.set_readable_text("Barchester")));
    editor.revalidate(Some(&map));
    let services: Vec<_> = with_code(&editor, IssueCode::UnknownLocation)
        .iter()
        .map(|i| i.service_ref.as_deref())
        .collect();
    assert_eq!(services, [Some("1A01"), Some("2B01")]);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
}

#[test]
fn reports_a_start_position_the_map_cannot_hold_a_train_on() {
    let (map, _) = railway();
    let mut editor = two_services_on(&map);
    editor.begin_cell_pick(pick("1A01", 0, PickField::Front));
    // why: (5, 0) is the right-hand exit, so a train nose-out of it would leave the map as it moved.
    editor.complete_cell_pick(Cell { gx: 5, gy: 0 }, Some(&map));
    assert!(codes(&editor).contains(&IssueCode::StartOnExit));
}

#[test]
fn survives_a_save_and_load_issues_and_all() {
    let (map, _) = railway();
    let mut editor = two_services_on(&map);
    let saved = editor.timetable().clone();
    let text = saved.to_yaml().unwrap();
    editor.load(Arc::new(create_empty_timetable(0.0)), Some(&map));
    assert!(editor.timetable().services.is_empty());
    let read = Timetable::from_yaml(&text).unwrap();
    editor.load(Arc::new(read), Some(&map));
    assert_eq!(editor.timetable(), &saved);
    assert_eq!(editor.issues(), []);
    assert_eq!(editor.selected_ref(), Some("1A01"));
}

/// `1A01` with its third action picking a front cell, then another action before it.
fn picking_front() -> TimetableEditor {
    let mut editor = two();
    editor.add_action("1A01", start_new(), None, Some(1));
    editor.select_action(Some(1));
    editor.begin_cell_pick(pick("1A01", 1, PickField::Front));
    editor
}

fn start_new() -> Action {
    action(json!({ "kind": "startNew", "time": t("06:00"),
        "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } }))
}

#[test]
fn a_pick_is_cancelled_once_its_action_is_no_longer_open() {
    let leave: [fn(&mut TimetableEditor); 3] = [
        |editor| editor.select_action(None),
        |editor| editor.select_action(Some(0)),
        |editor| {
            editor.add_action("1A01", start_new(), None, None);
            editor.select_action(Some(3));
        },
    ];
    for leave in leave {
        let mut editor = picking_front();
        leave(&mut editor);
        assert_eq!(editor.pending_cell_pick(), None);
        let before = editor.timetable().clone();
        editor.complete_cell_pick(Cell { gx: 9, gy: 9 }, None);
        assert!(Arc::ptr_eq(&before, editor.timetable()));
    }
}

#[test]
fn a_pick_is_kept_when_its_action_is_selected_again() {
    let mut editor = picking_front();
    editor.select_action(Some(1));
    assert_eq!(
        editor.pending_cell_pick(),
        Some(&pick("1A01", 1, PickField::Front))
    );
}

#[test]
fn a_pick_and_the_selection_follow_an_action_that_moves() {
    let mut editor = picking_front();
    editor.remove_action("1A01", 0, None);
    assert_eq!(editor.selected_action(), Some(0));
    assert_eq!(
        editor.pending_cell_pick(),
        Some(&pick("1A01", 0, PickField::Front))
    );
    editor.move_action("1A01", 0, 1, None);
    assert_eq!(editor.selected_action(), Some(1));
    // why: selecting the action where it now is must not take the pick away.
    editor.select_action(Some(1));
    assert_eq!(
        editor.pending_cell_pick(),
        Some(&pick("1A01", 1, PickField::Front))
    );
}

fn leaving(time: &str, exits: &[i32]) -> Action {
    let exits: Vec<_> = exits
        .iter()
        .map(|gx| json!({ "gx": gx, "gy": 0 }))
        .collect();
    action(json!({ "kind": "finishExit", "time": t(time), "exits": exits }))
}

/// Picking the second of three exits.
fn picking_exit() -> TimetableEditor {
    let mut editor = two();
    editor.update_action("1A01", 1, leaving("06:30", &[1, 2, 3]), None);
    editor.select_action(Some(1));
    editor.begin_cell_pick(PendingCellPick {
        exit_index: Some(1),
        ..pick("1A01", 1, PickField::Exit)
    });
    editor
}

#[test]
fn removing_any_exit_cancels_the_pick_of_one() {
    for left in [[2, 3], [1, 3], [1, 2]] {
        let mut editor = picking_exit();
        editor.update_action("1A01", 1, leaving("06:30", &left), None);
        assert_eq!(editor.pending_cell_pick(), None, "{left:?}");
        let before = editor.timetable().clone();
        editor.complete_cell_pick(Cell { gx: 9, gy: 9 }, None);
        assert!(Arc::ptr_eq(&before, editor.timetable()), "{left:?}");
    }
}

#[test]
fn a_pick_of_an_exit_outlasts_edits_that_remove_none() {
    let edits = [
        leaving("06:30", &[1, 2, 3, 4]),
        leaving("06:30", &[7, 2, 3]),
        leaving("06:40", &[1, 2, 3]),
    ];
    for edit in edits {
        let mut editor = picking_exit();
        editor.update_action("1A01", 1, edit, None);
        assert!(editor.pending_cell_pick().is_some());
    }
}
