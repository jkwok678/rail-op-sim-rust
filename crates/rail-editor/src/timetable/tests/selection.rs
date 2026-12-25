//! What stays selected, and picked for, after an edit.

use super::*;

fn turn() -> Action {
    action(json!({ "kind": "changeDirection", "time": t("06:10") }))
}

/// 1A01 is `startNew`, `changeDirection`, `finishNewService`.
fn with_turn() -> TimetableEditor {
    let mut editor = two();
    editor.add_action("1A01", turn(), None, Some(1));
    editor
}

#[test]
fn stays_with_the_chosen_action_when_one_before_it_goes_or_comes() {
    let mut editor = with_turn();
    editor.select_service(Some("1A01"), Some(2));
    editor.remove_action("1A01", 1, None);
    assert_eq!(editor.selected_action(), Some(1));
    editor.add_action("1A01", turn(), None, Some(0));
    assert_eq!(editor.selected_action(), Some(2));
    editor.move_action("1A01", 0, 99, None);
    assert_eq!(editor.selected_action(), Some(1));
    editor.remove_action("1A01", 1, None);
    assert_eq!(editor.selected_action(), None);
}

#[test]
fn tells_two_equal_actions_apart_by_what_was_done() {
    let mut editor = with_turn();
    editor.add_action("1A01", turn(), None, Some(1));
    editor.select_service(Some("1A01"), Some(2));
    editor.remove_action("1A01", 1, None);
    assert_eq!(editor.selected_action(), Some(1));
    editor.add_action("1A01", turn(), None, Some(1));
    assert_eq!(editor.selected_action(), Some(2));
    editor.remove_action("1A01", 2, None);
    assert_eq!(editor.selected_action(), None);
}

#[test]
fn keeps_the_row_of_an_action_edited_to_match_another() {
    let mut editor = with_turn();
    editor.add_action(
        "1A01",
        action(json!({ "kind": "changeDirection", "time": t("06:20") })),
        None,
        Some(2),
    );
    editor.select_service(Some("1A01"), Some(2));
    editor.update_action("1A01", 2, turn(), None);
    assert_eq!(editor.selected_action(), Some(2));
    editor.undo(None);
    assert_eq!(editor.selected_action(), Some(2));
    editor.redo(None);
    assert_eq!(editor.selected_action(), Some(2));
}

#[test]
fn keeps_a_pick_through_an_edit_elsewhere_and_moves_it_with_its_action() {
    let mut editor = with_turn();
    let rear = pick("1A01", 0, PickField::Rear);
    editor.begin_cell_pick(rear.clone());
    editor.set_title("Weekday", None);
    assert_eq!(editor.pending_cell_pick(), Some(&rear));
    editor.move_action("1A01", 0, 1, None);
    assert_eq!(
        editor.pending_cell_pick(),
        Some(&pick("1A01", 1, PickField::Rear))
    );
}

#[test]
fn drops_a_pick_when_its_action_goes_or_changes_kind() {
    let edits: [fn(&mut TimetableEditor); 4] = [
        |editor| editor.remove_service("1A01", None, None),
        |editor| editor.set_reference("1A01", "1A09", None),
        |editor| editor.remove_action("1A01", 0, None),
        |editor| {
            let start = json!({ "kind": "startNewService", "time": t("06:10"), "fromRef": "2B01" });
            editor.update_action("1A01", 0, action(start), None);
        },
    ];
    for edit in edits {
        let mut editor = with_turn();
        editor.begin_cell_pick(pick("1A01", 0, PickField::Rear));
        edit(&mut editor);
        assert_eq!(editor.pending_cell_pick(), None);
    }
}

#[test]
fn ignores_a_service_that_is_gone_and_an_action_past_the_end() {
    let mut editor = with_turn();
    editor.select_service(Some("2B01"), Some(1));
    editor.select_service(Some("9Z99"), Some(0));
    assert_eq!(editor.selected_ref(), Some("2B01"));
    assert_eq!(editor.selected_action(), Some(1));
    editor.select_service(Some("2B01"), Some(7));
    assert_eq!(editor.selected_action(), None);
}

#[test]
fn goes_to_the_entry_above_when_a_new_empty_comment_is_undone() {
    let mut tt = two_services();
    tt.comments = serde_json::from_value(json!([{ "text": "", "above": 0 }])).unwrap();
    let mut editor = loaded(tt);
    editor.select_service(Some("2B01"), None);
    editor.add_comment(None);
    assert_eq!(editor.selected_comment(), Some(1));
    editor.undo(None);
    assert_eq!(editor.selected_ref(), Some("2B01"));
    assert_eq!(editor.selected_comment(), None);
}
