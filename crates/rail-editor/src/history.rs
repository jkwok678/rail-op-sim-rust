//! The edits that can be undone and done again.

use std::collections::VecDeque;

use rail_core::map::EditRecord;

/// why: a long session must not grow the list without bound.
const LIMIT: usize = 100;

#[derive(Debug, Clone)]
struct Step {
    label: String,
    record: EditRecord,
}

/// why: a step holds only what puts the edit back, so the history stays the size of the edits.
#[derive(Debug, Clone, Default)]
pub struct History {
    past: VecDeque<Step>,
    future: Vec<Step>,
}

impl History {
    pub fn push(&mut self, label: String, record: EditRecord) {
        self.past.push_back(Step { label, record });
        if self.past.len() > LIMIT {
            self.past.pop_front();
        }
        self.future.clear();
    }

    /// Takes the last step back with `put_back`, which returns what does it again.
    pub fn undo(&mut self, put_back: impl FnOnce(EditRecord) -> EditRecord) -> bool {
        let Some(Step { label, record }) = self.past.pop_back() else {
            return false;
        };
        let record = put_back(record);
        self.future.push(Step { label, record });
        true
    }

    pub fn redo(&mut self, put_back: impl FnOnce(EditRecord) -> EditRecord) -> bool {
        let Some(Step { label, record }) = self.future.pop() else {
            return false;
        };
        let record = put_back(record);
        self.past.push_back(Step { label, record });
        true
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }

    /// The name of the step that undo would take back.
    pub fn undo_label(&self) -> Option<&str> {
        self.past.back().map(|step| step.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.future.last().map(|step| step.label.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(history: &mut History, label: &str) {
        history.push(label.to_owned(), EditRecord::default());
    }

    #[test]
    fn undo_and_redo_name_their_steps() {
        let mut history = History::default();
        assert!(!history.undo(|record| record));
        step(&mut history, "Add straight");
        step(&mut history, "Delete element");
        assert_eq!(history.undo_label(), Some("Delete element"));
        assert!(history.undo(|record| record));
        assert_eq!(history.undo_label(), Some("Add straight"));
        assert_eq!(history.redo_label(), Some("Delete element"));
        assert!(history.redo(|record| record));
        assert_eq!(history.redo_label(), None);
    }

    #[test]
    fn a_new_step_drops_what_could_be_done_again() {
        let mut history = History::default();
        step(&mut history, "one");
        history.undo(|record| record);
        step(&mut history, "two");
        assert_eq!(history.redo_label(), None);
    }

    #[test]
    fn only_the_last_hundred_are_kept() {
        let mut history = History::default();
        for at in 0..=LIMIT {
            step(&mut history, &at.to_string());
        }
        let mut undone = 0;
        while history.undo(|record| record) {
            undone += 1;
        }
        assert_eq!(undone, LIMIT);
        assert_eq!(history.redo_label(), Some("1"));
    }
}
