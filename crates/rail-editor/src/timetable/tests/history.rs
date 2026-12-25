//! What counts as one step, and what undo brings back.

use rail_core::timetable::{Service, action_time};

use super::super::history::History;
use super::*;

fn start() -> Timetable {
    timetable(json!({ "version": 1, "startTime": 0, "services": [
        { "ref": "1A01", "actions": [
            { "kind": "stop", "location": "Ashfield", "arrive": 60, "depart": 120 },
            { "kind": "finishExit", "time": 300, "exits": [{ "gx": 1, "gy": 1 }] },
        ] },
    ] }))
}

fn with_service(from: &Timetable, change: impl FnOnce(&mut Service)) -> Timetable {
    let mut next = from.clone();
    change(&mut next.services[0]);
    next
}

fn described(from: &Timetable, text: &str) -> Timetable {
    with_service(from, |s| s.description = Some(text.to_owned()))
}

fn with_exits(from: &Timetable, count: usize) -> Timetable {
    with_service(from, |s| {
        if let Action::FinishExit(exit) = &mut s.actions[1] {
            exit.exits = vec![Cell { gx: 0, gy: 0 }; count];
        }
    })
}

fn record(history: &mut History, versions: &[Timetable]) {
    for pair in versions.windows(2) {
        history.record(&Arc::new(pair[0].clone()), &pair[1]);
    }
}

/// The states undo goes through, newest first.
fn past(history: &History, present: &Timetable) -> Vec<Timetable> {
    let mut history = history.clone();
    let mut present = Arc::new(present.clone());
    std::iter::from_fn(|| {
        present = history.undo(&present)?;
        Some(Timetable::clone(&present))
    })
    .collect()
}

fn steps(versions: &[Timetable]) -> Vec<Timetable> {
    let mut history = History::default();
    record(&mut history, versions);
    past(&history, versions.last().unwrap())
}

#[test]
fn counts_typing_in_one_field_as_one_step() {
    let a = start();
    let typed = [
        a.clone(),
        described(&a, "L"),
        described(&a, "Lo"),
        described(&a, "Local"),
    ];
    assert_eq!(steps(&typed), [a]);
}

#[test]
fn starts_another_step_for_another_field_of_the_same_action() {
    let times = |from: &Timetable, to_arrive: f64, to_depart: f64| {
        with_service(from, |s| {
            if let Action::Stop(stop) = &mut s.actions[0] {
                stop.arrive = Some(to_arrive);
                stop.depart = Some(to_depart);
            }
        })
    };
    let a = start();
    let arrived = times(&a, 70.0, 120.0);
    let departed = times(&a, 70.0, 130.0);
    assert_eq!(steps(&[a.clone(), arrived.clone(), departed]), [arrived, a]);
}

#[test]
fn starts_another_step_for_a_field_left_and_returned_to() {
    let a = start();
    let first = described(&a, "Local");
    let second = described(&a, "Local train");
    let mut history = History::default();
    record(&mut history, &[a.clone(), first.clone()]);
    history.end_field_edit();
    record(&mut history, &[first.clone(), second.clone()]);
    assert_eq!(past(&history, &second), [first, a]);
}

#[test]
fn keeps_rows_added_one_after_another_apart() {
    let a = start();
    let two = with_exits(&a, 2);
    let three = with_exits(&two, 3);
    assert_eq!(steps(&[a.clone(), two.clone(), three]), [two, a]);
}

#[test]
fn leaves_no_step_when_typing_ends_where_it_began() {
    let a = start();
    let renamed = with_service(&a, |s| "1A02".clone_into(&mut s.reference));
    assert_eq!(steps(&[a.clone(), renamed, a]), []);
}

#[test]
fn ignores_an_edit_that_changes_nothing() {
    let a = Arc::new(start());
    let mut history = History::default();
    assert!(!history.record(&a, &start()));
    assert!(!history.can_undo());
}

#[test]
fn keeps_the_last_100_steps() {
    let a = start();
    let versions: Vec<Timetable> = (0..150).map(|n| with_exits(&a, n + 2)).collect();
    let past = steps(&versions);
    assert_eq!(past.len(), 100);
    assert_eq!(past.first(), versions.get(148));
}

#[test]
fn drops_the_steps_ahead_once_something_new_is_done() {
    let a = start();
    let two = with_exits(&a, 2);
    let mut history = History::default();
    record(&mut history, &[a.clone(), two.clone()]);
    history.undo(&Arc::new(two));
    record(&mut history, &[a.clone(), with_exits(&a, 3)]);
    assert!(!history.can_redo());
}

#[test]
fn brings_back_a_deleted_service_shows_it_and_rechecks() {
    let mut editor = two();
    let before = editor.timetable().clone();
    editor.remove_service("2B01", None, None);
    assert!(codes(&editor).contains(&IssueCode::UnknownServiceRef));
    editor.undo(None);
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert!(codes(&editor).is_empty());
    assert_eq!(editor.selected_ref(), Some("2B01"));
    editor.redo(None);
    assert_eq!(editor.timetable().services.len(), 1);
    assert_eq!(editor.selected_ref(), Some("1A01"));
}

#[test]
fn keeps_the_service_on_screen_when_the_step_removes_another() {
    let mut editor = two();
    editor.add_service(None, None);
    editor.select_service(Some("2B01"), Some(1));
    editor.undo(None);
    assert_eq!(editor.timetable().services.len(), 2);
    assert_eq!(editor.selected_ref(), Some("2B01"));
    assert_eq!(editor.selected_action(), Some(1));
}

#[test]
fn follows_a_headcode_back_to_what_it_was() {
    let mut editor = two();
    editor.set_reference("1A01", "1A99", None);
    editor.undo(None);
    assert_eq!(editor.selected_ref(), Some("1A01"));
}

#[test]
fn follows_a_moved_action_back_to_its_place() {
    let mut editor = two();
    editor.select_action(Some(0));
    editor.move_action("1A01", 0, 1, None);
    editor.undo(None);
    assert_eq!(kinds(&editor, 0), ["startNew", "finishNewService"]);
    assert_eq!(editor.selected_action(), Some(0));
}

#[test]
fn takes_away_an_added_action_and_the_train_that_came_with_it_together() {
    let mut editor = two();
    editor.add_service(None, Some("3C01"));
    let start = action(json!({ "kind": "startNew", "time": t("08:00"),
        "rear": { "gx": 0, "gy": 0 }, "front": { "gx": 1, "gy": 0 } }));
    editor.add_action("3C01", start, None, None);
    assert!(editor.timetable().services[2].train.is_some());
    editor.undo(None);
    assert_eq!(editor.timetable().services[2], bare(&["3C01"]).services[0]);
}

#[test]
fn drops_a_map_pick_whose_action_may_have_gone() {
    let mut editor = two();
    editor.set_title("Weekday", None);
    editor.begin_cell_pick(pick("1A01", 0, PickField::Rear));
    editor.undo(None);
    assert_eq!(editor.pending_cell_pick(), None);
}

#[test]
fn forgets_the_steps_of_the_timetable_a_load_replaces() {
    let mut editor = two();
    editor.set_title("Weekday", None);
    editor.undo(None);
    editor.load(Arc::new(two_services()), None);
    let loaded = editor.timetable().clone();
    editor.undo(None);
    editor.redo(None);
    assert!(Arc::ptr_eq(&loaded, editor.timetable()));
}

fn start_of_2b01(editor: &TimetableEditor) -> f64 {
    action_time(&editor.timetable().services[1].actions[0]).unwrap()
}

#[test]
fn shifting_moves_only_that_service_and_reports_the_broken_link() {
    let mut editor = two();
    let linked = editor.timetable().services[0].clone();
    assert_eq!(editor.shift_service("2B01", 300.0, None), None);
    assert_eq!(start_of_2b01(&editor), t("06:35"));
    assert_eq!(editor.timetable().services[0], linked);
    assert!(!codes(&editor).is_empty());
}

#[test]
fn makes_each_shift_its_own_undo_step_even_with_a_single_time() {
    let mut editor = two();
    editor.shift_service("2B01", 60.0, None);
    editor.shift_service("2B01", 60.0, None);
    editor.undo(None);
    assert_eq!(start_of_2b01(&editor), t("06:31"));
    editor.undo(None);
    assert_eq!(start_of_2b01(&editor), t("06:30"));
    assert!(!editor.can_undo());
}

#[test]
fn does_not_join_a_shift_to_the_typing_around_it() {
    let mut editor = two();
    let typed = |editor: &mut TimetableEditor, time: &str| {
        let start =
            action(json!({ "kind": "startNewService", "time": t(time), "fromRef": "1A01" }));
        editor.update_action("2B01", 0, start, None);
    };
    typed(&mut editor, "06:40");
    editor.shift_service("2B01", 60.0, None);
    typed(&mut editor, "06:50");
    editor.undo(None);
    assert_eq!(start_of_2b01(&editor), t("06:41"));
    editor.undo(None);
    assert_eq!(start_of_2b01(&editor), t("06:40"));
    editor.undo(None);
    assert!(!editor.can_undo());
}

#[test]
fn a_refused_shift_changes_nothing_and_names_the_time() {
    let mut editor = two();
    let before = editor.timetable().clone();
    assert_eq!(
        editor.shift_service("1A01", -6.0 * 3600.0, None),
        Some(t("05:55"))
    );
    assert!(Arc::ptr_eq(&before, editor.timetable()));
    assert!(!editor.can_undo());
}
