//! When to write the autosave, and what of it.

use std::time::{Duration, Instant};

/// why: short, so that closing seconds after a change still keeps the session.
pub const AUTOSAVE_DEBOUNCE: Duration = Duration::from_millis(1000);

/// What the app's state is at. Each number goes up, or at least changes, when what it counts changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Revisions {
    /// The railway, the timetable and the format they are saved in.
    pub documents: u64,
    /// The mode, the session's snapshot and whether it failed.
    pub place: u64,
}

/// What is stored, as far as this run of the app knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stored {
    stamp: u64,
    documents: u64,
}

/// One per store, remembering which documents it last wrote so that a save can leave them alone.
///
/// why: it starts from what the app holds at boot, so an untouched app never
/// overwrites the session that is there to be resumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autosave {
    seen: Revisions,
    stored: Option<Stored>,
    /// The documents revision of the save in hand.
    writing: Option<u64>,
    due_at: Option<Instant>,
    dirty: bool,
    failed: bool,
}

impl Autosave {
    pub fn new(at_boot: Revisions) -> Self {
        Self {
            seen: at_boot,
            stored: None,
            writing: None,
            due_at: None,
            dirty: false,
            failed: false,
        }
    }

    /// The stored autosave was applied, so its documents are the ones in hand.
    pub fn restored(&mut self, stamp: u64, now_at: Revisions) {
        self.seen = now_at;
        self.stored = Some(Stored {
            stamp,
            documents: now_at.documents,
        });
    }

    /// Call whenever the revisions may have moved. A change starts the wait over.
    pub fn note(&mut self, now: Instant, revisions: Revisions) {
        if revisions == self.seen {
            return;
        }
        self.seen = revisions;
        self.dirty = true;
        self.due_at = now.checked_add(AUTOSAVE_DEBOUNCE);
    }

    /// When to ask `due` again, if at all.
    pub fn deadline(&self) -> Option<Instant> {
        self.due_at
    }

    /// Whether to save now. After a yes, call `needs_documents`, then `saved` or `failed`.
    pub fn due(&mut self, now: Instant) -> bool {
        self.due_at.is_some_and(|at| now >= at) && self.flush()
    }

    /// Whether there is anything to save at once, as when the app is hidden or closed.
    pub fn flush(&mut self) -> bool {
        self.due_at = None;
        if !self.dirty {
            return false;
        }
        self.dirty = false;
        self.writing = Some(self.seen.documents);
        true
    }

    /// Whether this save writes the documents too, or only the session.
    /// `stored` is what the store gives its `capture`.
    pub fn needs_documents(&self, stored: Option<u64>) -> bool {
        // why: another copy of the app that writes changes the stamp, and then what is known here says nothing.
        !self.stored.is_some_and(|known| {
            Some(known.stamp) == stored && known.documents == self.seen.documents
        })
    }

    pub fn saved(&mut self, stamp: u64) {
        if let Some(documents) = self.writing.take() {
            self.stored = Some(Stored { stamp, documents });
        }
        self.failed = false;
    }

    /// why: still unsaved, so the next change, hide or close tries again.
    pub fn failed(&mut self) {
        self.writing = None;
        self.dirty = true;
        self.failed = true;
    }

    /// Whether the last save could not be written.
    pub fn has_failed(&self) -> bool {
        self.failed
    }
}

#[cfg(test)]
mod tests;
