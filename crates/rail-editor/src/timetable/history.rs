//! The states of the timetable that can be gone back to.

use std::{collections::VecDeque, sync::Arc};

use rail_core::timetable::Timetable;
use serde::Serialize;
use serde_json::Value;

/// why: the same depth as the railway's own history.
const LIMIT: usize = 100;

#[derive(Debug, Clone, Default)]
pub(super) struct History {
    /// why: whole timetables, oldest first.
    past: VecDeque<Arc<Timetable>>,
    /// Newest last.
    future: Vec<Arc<Timetable>>,
    /// why: the field being typed in. Fields save on every keystroke, and one visit to a field should be one step.
    open_field: Option<String>,
}

impl History {
    /// Notes the edit from `before` to `after`. False when it changes nothing.
    pub(super) fn record(&mut self, before: &Arc<Timetable>, after: &Timetable) -> bool {
        let changes = changes_between(before, after);
        if changes.count == 0 {
            return false;
        }
        let field = changes.field.filter(|_| changes.count == 1);
        if field.is_some()
            && field == self.open_field
            && let Some(start) = self.past.back()
        {
            // why: typing back to where the field began leaves nothing to undo.
            if changes_between(start, after).count == 0 {
                self.past.pop_back();
                self.future.clear();
                self.open_field = None;
            }
            return true;
        }
        self.past.push_back(before.clone());
        if self.past.len() > LIMIT {
            self.past.pop_front();
        }
        self.future.clear();
        self.open_field = field;
        true
    }

    pub(super) fn undo(&mut self, present: &Arc<Timetable>) -> Option<Arc<Timetable>> {
        let timetable = self.past.pop_back()?;
        self.future.push(present.clone());
        self.open_field = None;
        Some(timetable)
    }

    pub(super) fn redo(&mut self, present: &Arc<Timetable>) -> Option<Arc<Timetable>> {
        let timetable = self.future.pop()?;
        self.past.push_back(present.clone());
        self.open_field = None;
        Some(timetable)
    }

    pub(super) fn end_field_edit(&mut self) {
        self.open_field = None;
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

/// How two timetables differ, counted no further than it matters.
#[derive(Default)]
struct Changes {
    count: usize,
    /// why: the path of a single typed value. A list or a whole object coming or going is a deliberate edit of its own, never part of typing.
    field: Option<String>,
}

impl Changes {
    fn add(&mut self, path: &str, typed: bool) {
        self.count += 1;
        self.field = (typed && self.count == 1).then(|| path.to_owned());
    }

    fn enough(&self) -> bool {
        self.count > 1
    }
}

fn changes_between(before: &Timetable, after: &Timetable) -> Changes {
    let mut changes = Changes::default();
    if before.version != after.version {
        changes.add("/version", true);
    }
    if before.title != after.title {
        changes.add("/title", true);
    }
    if before.start_time.to_bits() != after.start_time.to_bits() {
        changes.add("/startTime", true);
    }
    list_changes("/services", &before.services, &after.services, &mut changes);
    // why: the file has no `comments` at all when there are none, so the list itself comes or goes.
    if before.comments.is_empty() != after.comments.is_empty() {
        changes.add("/comments", false);
    } else {
        list_changes("/comments", &before.comments, &after.comments, &mut changes);
    }
    changes
}

/// why: unchanged items are passed over before anything is built from them, as this runs on every keystroke.
fn list_changes<T: PartialEq + Serialize>(
    path: &str,
    before: &[T],
    after: &[T],
    changes: &mut Changes,
) {
    for index in 0..before.len().max(after.len()) {
        if changes.enough() {
            return;
        }
        let (old, new) = (before.get(index), after.get(index));
        if old == new {
            continue;
        }
        let at = format!("{path}/{index}");
        let values = old.zip(new).and_then(|(a, b)| {
            serde_json::to_value(a)
                .ok()
                .zip(serde_json::to_value(b).ok())
        });
        match values {
            Some((a, b)) => value_changes(&at, Some(&a), Some(&b), changes),
            None => changes.add(&at, false),
        }
    }
}

const fn is_list(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Object(_) | Value::Array(_)))
}

fn value_changes(path: &str, before: Option<&Value>, after: Option<&Value>, changes: &mut Changes) {
    if before == after || changes.enough() {
        return;
    }
    match (before, after) {
        (Some(Value::Object(old)), Some(Value::Object(new))) => {
            let added = new.keys().filter(|key| !old.contains_key(*key));
            for key in old.keys().chain(added) {
                value_changes(
                    &format!("{path}/{key}"),
                    old.get(key),
                    new.get(key),
                    changes,
                );
            }
        }
        (Some(Value::Array(old)), Some(Value::Array(new))) => {
            for index in 0..old.len().max(new.len()) {
                let at = format!("{path}/{index}");
                value_changes(&at, old.get(index), new.get(index), changes);
            }
        }
        _ => changes.add(path, !is_list(before) && !is_list(after)),
    }
}
