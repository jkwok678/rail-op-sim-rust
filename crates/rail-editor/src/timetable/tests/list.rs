//! Cutting, pasting, moving, comments and sorting.

use super::*;

fn three() -> TimetableEditor {
    let mut tt = two_services();
    tt.services.push(bare(&["3C01"]).services.remove(0));
    loaded(tt)
}

const START: [&str; 3] = ["1A01", "2B01", "3C01"];

#[test]
fn pastes_below_the_selected_service_again_and_again() {
    let mut editor = three();
    editor.copy_entry();
    editor.paste_entry(None);
    assert_eq!(editor.selected_ref(), Some("1A02"));
    editor.paste_entry(None);
    assert_eq!(editor.selected_ref(), Some("1A03"));
    assert_eq!(refs(&editor), ["1A01", "1A02", "1A03", "2B01", "3C01"]);
    let services = &editor.timetable().services;
    let mut copy = services[0].clone();
    "1A02".clone_into(&mut copy.reference);
    assert_eq!(services[1], copy);
}

#[test]
fn pastes_at_the_end_with_nothing_selected() {
    let mut editor = three();
    editor.copy_entry();
    editor.select_service(None, None);
    editor.paste_entry(None);
    assert_eq!(refs(&editor), ["1A01", "2B01", "3C01", "1A02"]);
}

#[test]
fn puts_back_a_cut_service() {
    for reference in ["2B01", "3C01"] {
        let mut editor = three();
        let before = editor.timetable().clone();
        editor.select_service(Some(reference), None);
        editor.cut_entry(None);
        assert!(!refs(&editor).contains(&reference));
        editor.paste_entry(None);
        assert_eq!(**editor.timetable(), *before);
        assert_eq!(editor.selected_ref(), Some(reference));
    }
}

#[test]
fn selects_the_new_first_service_after_cutting_the_first_and_nothing_after_the_last() {
    let mut editor = three();
    editor.cut_entry(None);
    assert_eq!(editor.selected_ref(), Some("2B01"));
    editor.cut_entry(None);
    editor.cut_entry(None);
    assert!(refs(&editor).is_empty());
    assert_eq!(editor.selected_ref(), None);
}

#[test]
fn does_nothing_without_a_service_to_act_on() {
    let mut editor = three();
    let before = editor.timetable().clone();
    editor.paste_entry(None);
    editor.move_entry(MoveDirection::Up, None);
    editor.select_service(None, None);
    editor.cut_entry(None);
    editor.copy_entry();
    editor.move_entry(MoveDirection::Down, None);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert!(!editor.can_undo());
    assert_eq!(editor.copied_entry(), None);
}

#[test]
fn keeps_the_copied_service_through_edits_undo_and_a_load() {
    let mut editor = three();
    editor.copy_entry();
    let copied = editor.copied_entry().cloned();
    editor.set_description("1A01", "Changed", None);
    editor.undo(None);
    editor.load(Arc::new(create_empty_timetable(0.0)), None);
    assert_eq!(editor.copied_entry().cloned(), copied);
    editor.paste_entry(None);
    assert_eq!(refs(&editor), ["1A01"]);
}

#[test]
fn keeps_a_moved_service_selected_through_undo_and_redo() {
    for (direction, after) in [
        (MoveDirection::Up, ["2B01", "1A01", "3C01"]),
        (MoveDirection::Down, ["1A01", "3C01", "2B01"]),
    ] {
        let mut editor = three();
        editor.select_service(Some("2B01"), Some(1));
        editor.move_entry(direction, None);
        assert_eq!(refs(&editor), after);
        editor.undo(None);
        assert_eq!(refs(&editor), START);
        assert_eq!(editor.selected_ref(), Some("2B01"));
        editor.redo(None);
        assert_eq!(refs(&editor), after);
        assert_eq!(editor.selected_ref(), Some("2B01"));
        assert_eq!(editor.selected_action(), Some(1));
    }
}

#[test]
fn undoes_and_redoes_a_cut() {
    for (reference, neighbour) in [("1A01", "2B01"), ("2B01", "1A01"), ("3C01", "2B01")] {
        let mut editor = three();
        editor.select_service(Some(reference), None);
        editor.cut_entry(None);
        assert_eq!(editor.selected_ref(), Some(neighbour));
        editor.select_action(Some(0));
        editor.undo(None);
        assert_eq!(refs(&editor), START);
        assert_eq!(editor.selected_ref(), Some(reference));
        assert_eq!(editor.selected_action(), None);
        editor.redo(None);
        assert_eq!(editor.selected_ref(), Some(neighbour));
    }
}

#[test]
fn undoes_and_redoes_a_paste() {
    let mut editor = three();
    editor.select_service(Some("2B01"), None);
    editor.copy_entry();
    editor.paste_entry(None);
    editor.undo(None);
    assert_eq!(refs(&editor), START);
    assert_eq!(editor.selected_ref(), Some("2B01"));
    editor.redo(None);
    assert_eq!(refs(&editor), ["1A01", "2B01", "2B02", "3C01"]);
    assert_eq!(editor.selected_ref(), Some("2B02"));
}

#[test]
fn still_goes_to_an_edit_made_in_another_service() {
    let mut editor = three();
    editor.set_description("2B01", "Changed", None);
    editor.undo(None);
    assert_eq!(editor.selected_ref(), Some("2B01"));
}

fn lines(editor: &TimetableEditor) -> Vec<String> {
    entries_of(editor.timetable()).iter().map(line).collect()
}

fn line(placed: &PlacedEntry<'_>) -> String {
    match placed.entry {
        TimetableEntry::Service(service) => service.reference.clone(),
        TimetableEntry::Comment(text) => format!("*{text}"),
    }
}

fn selected(editor: &TimetableEditor) -> Vec<String> {
    entries_of(editor.timetable())
        .iter()
        .filter(|placed| editor.selection.holds(placed))
        .map(line)
        .collect()
}

const HEADED: [&str; 5] = ["*Up", "1A01", "*Down", "2B01", "3C01"];

fn headed() -> TimetableEditor {
    let mut tt = bare(&["1A01", "2B01", "3C01"]);
    tt.comments = serde_json::from_value(serde_json::json!(
        [{ "text": "Up", "above": 0 }, { "text": "Down", "above": 1 }]
    ))
    .unwrap();
    loaded(tt)
}

/// why: every list operation must be one step that undo takes back whole and redo repeats.
fn expect_one_step(editor: &mut TimetableEditor, after: &[&str], chosen: &[&str]) {
    assert_eq!(lines(editor), after);
    assert_eq!(selected(editor), chosen);
    editor.undo(None);
    assert_eq!(lines(editor), HEADED);
    assert!(!editor.can_undo());
    editor.redo(None);
    assert_eq!(lines(editor), after);
}

#[test]
fn keeps_a_heading_when_the_first_service_below_it_is_deleted() {
    let mut editor = headed();
    editor.remove_service("2B01", None, None);
    expect_one_step(&mut editor, &["*Up", "1A01", "*Down", "3C01"], &["1A01"]);
}

#[test]
fn adds_a_service_after_the_last_comment() {
    let mut editor = headed();
    editor.remove_service("3C01", None, None);
    editor.remove_service("2B01", None, None);
    editor.add_service(None, Some("9Z99"));
    assert_eq!(lines(&editor), ["*Up", "1A01", "*Down", "9Z99"]);
}

#[test]
fn pastes_a_service_directly_below_the_selected_one_before_a_heading() {
    let mut editor = headed();
    editor.copy_entry();
    editor.paste_entry(None);
    let after = ["*Up", "1A01", "1A02", "*Down", "2B01", "3C01"];
    expect_one_step(&mut editor, &after, &["1A02"]);
}

#[test]
fn moves_a_service_past_a_heading_one_undo_step_each_time() {
    let mut editor = headed();
    let passed = ["*Up", "1A01", "2B01", "*Down", "3C01"];
    editor.select_service(Some("2B01"), None);
    editor.move_entry(MoveDirection::Up, None);
    assert_eq!(lines(&editor), passed);
    editor.move_entry(MoveDirection::Down, None);
    assert_eq!(lines(&editor), HEADED);
    editor.undo(None);
    assert_eq!(lines(&editor), passed);
    assert_eq!(selected(&editor), ["2B01"]);
    editor.undo(None);
    assert_eq!(lines(&editor), HEADED);
    assert_eq!(selected(&editor), ["2B01"]);
    assert!(!editor.can_undo());
}

#[test]
fn moves_a_heading_past_services_and_headings_and_keeps_it_selected() {
    let mut editor = headed();
    editor.select_comment(1);
    editor.move_entry(MoveDirection::Up, None);
    editor.move_entry(MoveDirection::Up, None);
    assert_eq!(lines(&editor), ["*Down", "*Up", "1A01", "2B01", "3C01"]);
    assert_eq!(selected(&editor), ["*Down"]);
    editor.undo(None);
    assert_eq!(selected(&editor), ["*Down"]);
    editor.undo(None);
    assert_eq!(lines(&editor), HEADED);
    assert_eq!(selected(&editor), ["*Down"]);
    assert!(!editor.can_undo());
    editor.redo(None);
    editor.redo(None);
    assert_eq!(selected(&editor), ["*Down"]);
}

#[test]
fn puts_a_cut_heading_back_in_its_place() {
    let mut editor = headed();
    editor.select_comment(1);
    editor.cut_entry(None);
    assert_eq!(selected(&editor), ["1A01"]);
    editor.paste_entry(None);
    assert_eq!(lines(&editor), HEADED);
    assert_eq!(selected(&editor), ["*Down"]);
    editor.undo(None);
    assert_eq!(selected(&editor), ["1A01"]);
    editor.undo(None);
    assert_eq!(selected(&editor), ["*Down"]);
}

#[test]
fn puts_back_a_service_cut_from_directly_below_a_heading() {
    let mut editor = headed();
    editor.select_service(Some("2B01"), None);
    editor.cut_entry(None);
    assert_eq!(selected(&editor), ["*Down"]);
    editor.paste_entry(None);
    assert_eq!(lines(&editor), HEADED);
}

#[test]
fn copies_a_heading_as_it_is_any_number_of_times() {
    let mut editor = headed();
    editor.select_comment(0);
    editor.copy_entry();
    editor.select_service(Some("3C01"), None);
    editor.paste_entry(None);
    editor.paste_entry(None);
    assert_eq!(lines(&editor)[5..], ["*Up", "*Up"]);
    assert_eq!(editor.selected_comment(), Some(3));
    assert_eq!(editor.selected_ref(), None);
}

#[test]
fn adds_a_comment_below_the_selected_entry_or_at_the_end() {
    let mut editor = headed();
    editor.add_comment(None);
    let after = ["*Up", "1A01", "*", "*Down", "2B01", "3C01"];
    expect_one_step(&mut editor, &after, &["*"]);
    editor.select_service(None, None);
    editor.add_comment(None);
    assert_eq!(lines(&editor).last().map(String::as_str), Some("*"));
}

#[test]
fn takes_typing_in_one_comment_as_one_step_apart_from_adding_it() {
    let mut editor = headed();
    editor.add_comment(None);
    for text in ["N", "Ne", "New"] {
        editor.update_comment(1, text, None);
    }
    assert_eq!(selected(&editor), ["*New"]);
    editor.select_service(Some("3C01"), None);
    editor.undo(None);
    assert_eq!(selected(&editor), ["*"]);
    editor.redo(None);
    assert_eq!(selected(&editor), ["*New"]);
    editor.undo(None);
    editor.undo(None);
    assert!(!editor.can_undo());
}

fn steps(editor: &TimetableEditor) -> usize {
    let mut editor = editor.clone();
    std::iter::from_fn(|| editor.can_undo().then(|| editor.undo(None))).count()
}

#[test]
fn does_not_join_typing_to_a_move_of_the_same_comment() {
    let mut editor = headed();
    editor.select_comment(1);
    editor.update_comment(1, "Down trains", None);
    editor.move_entry(MoveDirection::Down, None);
    editor.update_comment(1, "Down", None);
    assert_eq!(steps(&editor), 3);
}

#[test]
fn deletes_a_comment_whichever_one_is_selected() {
    for (chosen, at, left) in [
        (1, 1, &[][..]),
        (1, 0, &["*Down"][..]),
        (0, 1, &["*Up"][..]),
    ] {
        let mut editor = headed();
        editor.select_comment(chosen);
        editor.remove_comment(at, None);
        assert_eq!(selected(&editor), left);
        assert_eq!(editor.timetable().comments.len(), 1);
        editor.undo(None);
        assert_eq!(lines(&editor), HEADED);
    }
}

#[test]
fn stores_comments_first_when_a_sorted_order_is_kept() {
    let mut editor = headed();
    editor.select_comment(1);
    editor.set_service_order(ServiceOrder::Reference);
    editor.keep_service_order(None);
    let after = ["*Up", "*Down", "1A01", "2B01", "3C01"];
    expect_one_step(&mut editor, &after, &["*Down"]);
}

#[test]
fn clears_the_comment_when_a_service_is_selected_or_a_file_loaded() {
    let mut editor = headed();
    editor.select_comment(0);
    editor.select_service(Some("2B01"), None);
    assert_eq!(selected(&editor), ["2B01"]);
    editor.select_comment(0);
    editor.load(Arc::new(two_services()), None);
    assert_eq!(editor.selected_comment(), None);
}

fn unsorted() -> TimetableEditor {
    loaded(bare(&["3C01", "1A01", "2B01"]))
}

#[test]
fn sorting_the_list_leaves_the_timetable_alone() {
    let mut editor = unsorted();
    let before = editor.timetable().clone();
    editor.set_service_order(ServiceOrder::Reference);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert!(!editor.can_undo());
    // why: the keys step through the list as it is shown.
    editor.step_selected_service(MoveDirection::Down);
    assert_eq!(editor.selected_ref(), Some("1A01"));
}

#[test]
fn keeps_the_order_shown_in_one_undo_step_with_the_same_service_selected() {
    let sorted = ["1A01", "2B01", "3C01"];
    let mut editor = unsorted();
    editor.select_service(Some("2B01"), None);
    editor.set_service_order(ServiceOrder::Reference);
    editor.keep_service_order(None);
    assert_eq!(refs(&editor), sorted);
    assert_eq!(editor.service_order(), ServiceOrder::Timetable);
    assert_eq!(steps(&editor), 1);
    editor.undo(None);
    assert_eq!(refs(&editor), ["3C01", "1A01", "2B01"]);
    assert_eq!(editor.selected_ref(), Some("2B01"));
    editor.redo(None);
    assert_eq!(refs(&editor), sorted);
    assert_eq!(editor.selected_ref(), Some("2B01"));
}

#[test]
fn puts_a_service_cut_from_a_sorted_list_back_in_its_stored_place() {
    let mut editor = unsorted();
    editor.set_service_order(ServiceOrder::Reference);
    editor.select_service(Some("2B01"), None);
    editor.cut_entry(None);
    editor.paste_entry(None);
    assert_eq!(refs(&editor), ["3C01", "1A01", "2B01"]);
}

#[test]
fn goes_back_to_timetable_order_on_a_load() {
    let mut editor = unsorted();
    editor.set_service_order(ServiceOrder::Time);
    editor.load(Arc::new(create_empty_timetable(0.0)), None);
    assert_eq!(editor.service_order(), ServiceOrder::Timetable);
}
