mod history;
mod list;
mod map;
mod random;
mod selection;

use std::sync::Arc;

use rail_core::timetable::{
    Action, IssueCode, MoveDirection, Timetable, create_empty_timetable, parse_sim_time,
    parse_timetable,
};
use serde_json::{Value, json};

use super::*;

pub(crate) fn t(text: &str) -> f64 {
    parse_sim_time(text).unwrap()
}

pub(crate) fn action(value: Value) -> Action {
    serde_json::from_value(value).unwrap()
}

pub(crate) fn timetable(value: Value) -> Timetable {
    parse_timetable(value).unwrap()
}

pub(crate) fn two_services_json() -> Value {
    json!({
        "version": 1,
        "startTime": t("05:00"),
        "services": [
            {
                "ref": "1A01",
                "train": { "startSpeedKmh": 0, "maxSpeedKmh": 120, "massTonnes": 200,
                    "brakeForceTonnes": 100, "powerKw": 2000 },
                "actions": [
                    { "kind": "startNew", "time": t("05:55"),
                      "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } },
                    { "kind": "finishNewService", "time": t("06:30"), "nextRef": "2B01" },
                ],
            },
            {
                "ref": "2B01",
                "actions": [
                    { "kind": "startNewService", "time": t("06:30"), "fromRef": "1A01" },
                    { "kind": "finishRemainHere" },
                ],
            },
        ],
    })
}

pub(crate) fn two_services() -> Timetable {
    timetable(two_services_json())
}

pub(crate) fn loaded(timetable: Timetable) -> TimetableEditor {
    let mut editor = TimetableEditor::default();
    editor.load(Arc::new(timetable), None);
    editor
}

pub(crate) fn two() -> TimetableEditor {
    loaded(two_services())
}

/// Services with these headcodes and nothing in them.
pub(crate) fn bare(references: &[&str]) -> Timetable {
    let mut tt = create_empty_timetable(0.0);
    tt.services = references
        .iter()
        .map(|r| serde_json::from_value(json!({ "ref": r, "actions": [] })).unwrap())
        .collect();
    tt
}

pub(crate) fn refs(editor: &TimetableEditor) -> Vec<&str> {
    editor
        .timetable()
        .services
        .iter()
        .map(|s| s.reference.as_str())
        .collect()
}

pub(crate) fn kinds(editor: &TimetableEditor, service: usize) -> Vec<&'static str> {
    editor.timetable().services[service]
        .actions
        .iter()
        .map(|a| a.kind().as_str())
        .collect()
}

pub(crate) fn codes(editor: &TimetableEditor) -> Vec<IssueCode> {
    editor.issues().iter().map(|i| i.code).collect()
}

pub(crate) fn pick(reference: &str, action_index: usize, field: PickField) -> PendingCellPick {
    PendingCellPick {
        service_ref: reference.to_owned(),
        action_index,
        field,
        exit_index: None,
    }
}

#[test]
fn adds_a_service_selects_it_and_gives_it_an_unused_headcode() {
    let mut editor = TimetableEditor::default();
    assert_eq!(editor.add_service(None, None), "1A01");
    // why: an empty service is not a valid one, and the editor should say so before being asked.
    assert!(codes(&editor).contains(&IssueCode::NoActions));
    assert_eq!(editor.add_service(None, None), "1A02");
    assert_eq!(editor.selected_ref(), Some("1A02"));
    assert_eq!(editor.timetable().services.len(), 2);
}

#[test]
fn removes_a_service_and_clears_the_selection_only_if_it_was_selected() {
    let mut editor = two();
    editor.select_service(Some("2B01"), None);
    editor.remove_service("1A01", None, None);
    assert_eq!(editor.selected_ref(), Some("2B01"));
    editor.remove_service("2B01", None, None);
    assert_eq!(editor.selected_ref(), None);
}

#[test]
fn reports_the_reference_a_deleted_service_leaves_dangling() {
    let mut editor = two();
    assert_eq!(codes(&editor), []);
    editor.remove_service("2B01", None, None);
    assert!(codes(&editor).contains(&IssueCode::UnknownServiceRef));
}

#[test]
fn a_rename_takes_the_selection_with_it_but_not_to_a_taken_headcode() {
    let mut editor = two();
    let before = editor.timetable().clone();
    editor.set_reference("1A01", "2B01", None);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert_eq!(editor.selected_ref(), Some("1A01"));
    editor.set_reference("1A01", "1A99", None);
    assert_eq!(editor.selected_ref(), Some("1A99"));
    assert_eq!(refs(&editor), ["1A99", "2B01"]);
}

#[test]
fn with_one_headcode_twice_an_edit_takes_the_first_and_a_delete_the_one_asked_for() {
    let mut twice = two_services();
    "1A01".clone_into(&mut twice.services[1].reference);
    let mut editor = loaded(twice.clone());
    editor.set_reference("1A01", "1A99", None);
    assert_eq!(refs(&editor), ["1A99", "1A01"]);

    let mut editor = loaded(twice);
    let first = editor.timetable().services[0].clone();
    editor.remove_service("1A01", None, Some(1));
    assert_eq!(editor.timetable().services, [first]);
    assert_eq!(editor.selected_ref(), Some("1A01"));
}

#[test]
fn an_emptied_description_stays_as_empty_text() {
    let mut editor = two();
    editor.set_description("1A01", "Local", None);
    editor.set_description("1A01", "", None);
    assert_eq!(
        editor.timetable().services[0].description.as_deref(),
        Some("")
    );
}

#[test]
fn a_train_and_repeats_are_set_and_taken_away() {
    let mut editor = two();
    let train = editor.timetable().services[0].train;
    editor.set_train("2B01", train, None);
    assert_eq!(editor.timetable().services[1].train, train);
    editor.set_train("2B01", None, None);
    assert_eq!(editor.timetable().services[1].train, None);
    let repeat = rail_core::timetable::Repeat {
        interval_minutes: 30.0,
        headcode_increment: 2,
        count: 1,
    };
    editor.set_repeat("2B01", Some(repeat), None);
    assert_eq!(editor.timetable().services[1].repeat, Some(repeat));
}

#[test]
fn an_action_is_appended_or_inserted_where_asked() {
    let mut editor = two();
    let turn = action(json!({ "kind": "changeDirection", "time": t("06:00") }));
    editor.add_action("1A01", turn, None, Some(1));
    assert_eq!(
        kinds(&editor, 0),
        ["startNew", "changeDirection", "finishNewService"]
    );
}

#[test]
fn updates_one_action_and_leaves_the_rest() {
    let mut editor = two();
    let early = action(json!({ "kind": "startNew", "time": t("04:00"),
        "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } }));
    editor.update_action("1A01", 0, early, None);
    assert!(codes(&editor).contains(&IssueCode::StartBeforeTimetable));
    assert_eq!(editor.timetable().services[1].actions.len(), 2);
}

#[test]
fn marks_an_action_as_a_warning_in_one_undo_step() {
    let mut editor = two();
    let before = editor.timetable().services[0].actions[1].clone();
    let mut marked = serde_json::to_value(&before).unwrap();
    marked["warning"] = json!(true);
    editor.update_action("1A01", 1, action(marked), None);
    assert!(editor.timetable().services[0].actions[1].warning());
    editor.undo(None);
    assert_eq!(editor.timetable().services[0].actions[1], before);
}

#[test]
fn reorders_actions_and_keeps_the_moved_one_selected() {
    let mut editor = two();
    editor.select_action(Some(0));
    editor.move_action("1A01", 0, 1, None);
    assert_eq!(kinds(&editor, 0), ["finishNewService", "startNew"]);
    assert_eq!(editor.selected_action(), Some(1));
    assert!(codes(&editor).contains(&IssueCode::NoStart));
}

#[test]
fn a_move_from_outside_the_list_does_nothing_and_past_the_end_goes_last() {
    let mut editor = two();
    let before = editor.timetable().clone();
    editor.move_action("1A01", 5, 0, None);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    editor.move_action("1A01", 0, 9, None);
    assert_eq!(kinds(&editor, 0), ["finishNewService", "startNew"]);
}

#[test]
fn removes_an_action_and_drops_a_selection_pointing_at_it() {
    let mut editor = two();
    editor.select_action(Some(1));
    editor.remove_action("1A01", 1, None);
    assert_eq!(editor.selected_action(), None);
    assert!(codes(&editor).contains(&IssueCode::NoFinish));
}

#[test]
fn keys_step_services_move_the_selected_action_and_jump_to_problems() {
    let mut editor = two();
    assert!(editor.can_step());
    editor.step_selected_service(MoveDirection::Down);
    assert_eq!(editor.selected_ref(), Some("2B01"));
    editor.step_selected_service(MoveDirection::Down);
    assert_eq!(editor.selected_ref(), Some("1A01"));

    assert!(!editor.can_move_action_up() && !editor.can_move_action_down());
    editor.select_action(Some(0));
    assert!(!editor.can_move_action_up() && editor.can_move_action_down());
    editor.move_selected_action(MoveDirection::Down, None);
    assert_eq!(editor.selected_action(), Some(1));
    assert!(editor.can_move_action_up());

    editor.select_service(None, None);
    assert!(editor.can_next_issue());
    editor.jump_to_next_issue();
    assert_eq!(editor.selected_ref(), Some("1A01"));
    editor.undo(None);
    assert!(!editor.can_next_issue());
}

#[test]
fn the_toolbar_follows_the_selection_the_copy_and_the_order() {
    let mut editor = two();
    let toolbar = editor.service_toolbar();
    assert_eq!((toolbar.noun, toolbar.paste_noun), ("service", "service"));
    assert!(toolbar.can_copy && !toolbar.can_paste);
    assert!(!toolbar.can_move_up && toolbar.can_move_down);
    editor.add_comment(None);
    editor.copy_entry();
    let toolbar = editor.service_toolbar();
    assert_eq!((toolbar.noun, toolbar.paste_noun), ("comment", "comment"));
    assert!(toolbar.can_paste && toolbar.can_move_up);
    editor.set_service_order(ServiceOrder::Reference);
    let toolbar = editor.service_toolbar();
    assert!(toolbar.sorted && !toolbar.can_move_up && !toolbar.can_move_down);
}

#[test]
fn expanding_repeats_is_one_step_and_a_refusal_changes_nothing() {
    let mut editor = two();
    let before = editor.timetable().clone();
    editor.expand_repeats("1A01", None);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert!(!editor.can_undo());

    let mut editor = loaded(timetable(
        json!({ "version": 1, "startTime": 0, "services": [
        { "ref": "1A01", "repeat": { "intervalMinutes": 30, "headcodeIncrement": 2, "count": 1 },
          "actions": [{ "kind": "finishRemainHere" }] },
    ] }),
    ));
    editor.select_action(Some(0));
    editor.expand_repeats("1A01", None);
    assert_eq!(refs(&editor), ["1A01", "1A03"]);
    assert_eq!(editor.selected_action(), Some(0));
    editor.undo(None);
    assert_eq!(refs(&editor), ["1A01"]);
}

#[test]
fn an_edit_that_changes_nothing_keeps_the_same_timetable() {
    let mut editor = two();
    let before = editor.timetable().clone();
    editor.set_start_time(t("05:00"), None);
    editor.set_reference("1A01", "1A01", None);
    editor.remove_service("9Z99", None, None);
    editor.remove_action("1A01", 9, None);
    editor.update_comment(0, "x", None);
    editor.revalidate(None);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert!(!editor.can_undo());
}

#[test]
fn a_new_editor_holds_an_empty_timetable_and_reports_nothing() {
    let editor = TimetableEditor::default();
    assert_eq!(**editor.timetable(), create_empty_timetable(0.0));
    assert!(editor.issues().is_empty());
}

#[test]
fn the_start_time_is_checked_against_the_services() {
    let mut editor = two();
    editor.set_start_time(t("07:00"), None);
    assert!(codes(&editor).contains(&IssueCode::StartBeforeTimetable));
}

#[test]
fn a_load_selects_the_first_service_and_clears_any_pick_and_error() {
    let mut editor = two();
    editor.begin_cell_pick(pick("1A01", 0, PickField::Rear));
    editor.set_load_error(Some("No".to_owned()));
    let count = editor.load_count();
    editor.load(Arc::new(two_services()), None);
    assert_eq!(editor.load_count(), count + 1);
    assert_eq!(editor.selected_ref(), Some("1A01"));
    assert_eq!(editor.pending_cell_pick(), None);
    assert_eq!(editor.load_error(), None);
    assert!(editor.issues().is_empty());
}

#[test]
fn a_pick_fills_the_field_it_names() {
    let mut editor = two();
    editor.begin_cell_pick(pick("1A01", 0, PickField::Front));
    editor.complete_cell_pick(Cell { gx: 4, gy: 2 }, None);
    let Action::StartNew(start) = &editor.timetable().services[0].actions[0] else {
        panic!("wrong kind");
    };
    assert_eq!(start.front, Cell { gx: 4, gy: 2 });
    assert_eq!(start.rear, Cell { gx: 0, gy: 0 });
    assert_eq!(editor.pending_cell_pick(), None);
}

#[test]
fn a_picked_exit_is_appended_or_replaces_the_one_named() {
    let mut editor = two();
    let leave = action(json!({ "kind": "finishExit", "time": t("06:40"), "exits": [] }));
    editor.update_action("2B01", 1, leave, None);
    for (exit_index, cell) in [(None, 5), (Some(7), 2), (Some(0), 9)] {
        editor.begin_cell_pick(PendingCellPick {
            exit_index,
            ..pick("2B01", 1, PickField::Exit)
        });
        editor.complete_cell_pick(Cell { gx: cell, gy: 0 }, None);
    }
    let Action::FinishExit(exit) = &editor.timetable().services[1].actions[1] else {
        panic!("wrong kind");
    };
    assert_eq!(exit.exits, [Cell { gx: 9, gy: 0 }, Cell { gx: 2, gy: 0 }]);
}

#[test]
fn a_pick_leaves_an_action_of_the_wrong_kind_and_needs_to_be_armed() {
    let mut editor = two();
    let before = editor.timetable().clone();
    editor.complete_cell_pick(Cell { gx: 1, gy: 1 }, None);
    editor.begin_cell_pick(pick("1A01", 1, PickField::Rear));
    editor.complete_cell_pick(Cell { gx: 3, gy: 3 }, None);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert_eq!(editor.pending_cell_pick(), None);
}
