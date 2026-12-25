//! A long run of random edits over Lea Valley's timetable, undone and done again.

use rail_core::timetable::{ActionKind, repeat_group, reverse_service, validate_timetable};

use super::*;

const LEA_VALLEY: &str =
    include_str!("../../../../../test-data/Lea Valley Lines 2022.timetable.yaml");

/// xorshift, so that a run that fails can be run again.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }
}

fn edit(editor: &mut TimetableEditor, random: &mut Random) {
    let services = &editor.timetable().services;
    // why: mostly a few services, so that edits meet each other.
    let service = services[random.below(services.len().min(8))].clone();
    let reference = service.reference.clone();
    let reference = reference.as_str();
    let count = service.actions.len();
    let index = random.below(count + 1);
    let kind = ActionKind::ALL[random.below(ActionKind::ALL.len())];
    let seconds = 60.0 * (random.below(9) as f64 - 4.0);
    let text = ["", "L", "Lo", "Local"][random.below(4)];
    if random.below(3) == 0 {
        editor.select_service(Some(reference), Some(index));
    }
    match random.below(22) {
        0 => drop(editor.add_service(None, None)),
        1 => editor.remove_service(reference, None, None),
        2 => editor.set_reference(reference, &format!("9Z{:02}", random.below(20)), None),
        3 | 4 => editor.set_description(reference, text, None),
        5 => editor.set_train(reference, None, None),
        6 => drop(editor.shift_service(reference, seconds, None)),
        7 => {
            let new = create_action(kind, ActionSeed::default());
            editor.add_action(reference, new, None, Some(index));
        }
        8 => {
            if let Some(old) = editor.selected_service().and_then(|s| s.actions.first()) {
                let new = change_action_kind(old, kind, None);
                let selected = editor.selected_ref().unwrap().to_owned();
                editor.update_action(&selected, 0, new, None);
            }
        }
        9 => editor.remove_action(reference, index, None),
        10 => editor.move_action(reference, index, random.below(count + 1), None),
        11 => editor.cut_entry(None),
        12 => editor.copy_entry(),
        13 => editor.paste_entry(None),
        14 => editor.move_entry(MoveDirection::Up, None),
        15 => editor.move_entry(MoveDirection::Down, None),
        16 => editor.add_comment(None),
        17 => editor.update_comment(random.below(3), text, None),
        18 => editor.remove_comment(random.below(3), None),
        19 => editor.insert_service(&reverse_service(&service), None),
        20 => editor.set_title(text, None),
        _ => {
            let repeating = editor
                .timetable()
                .services
                .iter()
                .find(|s| repeat_group(editor.timetable(), &s.reference).is_some())
                .map(|s| s.reference.clone());
            if let Some(repeating) = repeating {
                editor.expand_repeats(&repeating, None);
            }
        }
    }
    editor.end_field_edit();
}

#[test]
fn random_edits_over_lea_valley_undo_and_redo_exactly() {
    let original = Arc::new(Timetable::from_yaml(LEA_VALLEY).unwrap());
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for _ in 0..4 {
        let mut editor = TimetableEditor::default();
        editor.load(original.clone(), None);
        // why: fewer than the history holds, so undo can reach the start.
        for _ in 0..90 {
            edit(&mut editor, &mut random);
            assert_eq!(
                editor.issues(),
                validate_timetable(editor.timetable(), None)
            );
        }
        let last = editor.timetable().clone();
        while editor.can_undo() {
            editor.undo(None);
        }
        assert_eq!(editor.timetable(), &original);
        assert_eq!(editor.issues(), validate_timetable(&original, None));
        while editor.can_redo() {
            editor.redo(None);
        }
        assert_eq!(editor.timetable(), &last);
    }
}
