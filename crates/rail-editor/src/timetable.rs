//! Writing a timetable, as plain rules over the document: edits, selection, undo and what the panels say.

mod actions;
mod edits;
mod history;
mod nav;
mod selection;
mod words;

pub use actions::*;
pub use nav::ServiceToolbar;
pub use words::*;

use std::sync::Arc;

use rail_core::{
    map::RailMap,
    timetable::{
        Action, ActionKind, Cell, PlacedEntry, Service, ServiceOrder, Timetable, TimetableEntry,
        TimetableIssue, create_empty_timetable, entries_of, validate_timetable,
    },
};

use history::History;
use selection::{Selection, selection_after, selection_of};

/// Which cell of an action a click on the map fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickField {
    Rear,
    Front,
    Exit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCellPick {
    pub service_ref: String,
    pub action_index: usize,
    pub field: PickField,
    /// why: which `finishExit` exit to replace. Past the end, or none, appends. Ignored for rear and front.
    pub exit_index: Option<usize>,
}

/// The entry last cut or copied.
#[derive(Debug, Clone, PartialEq)]
pub enum CopiedEntry {
    Service(Service),
    Comment(String),
}

impl CopiedEntry {
    fn entry(&self) -> TimetableEntry<'_> {
        match self {
            Self::Service(service) => TimetableEntry::Service(service),
            Self::Comment(text) => TimetableEntry::Comment(text),
        }
    }
}

impl From<TimetableEntry<'_>> for CopiedEntry {
    fn from(entry: TimetableEntry<'_>) -> Self {
        match entry {
            TimetableEntry::Service(service) => Self::Service(service.clone()),
            TimetableEntry::Comment(text) => Self::Comment(text.to_owned()),
        }
    }
}

/// The open timetable and everything about editing it.
///
/// why: every edit makes a new `Arc` and an edit that changes nothing keeps the same one, so
/// `Arc::ptr_eq` tells whether it changed.
#[derive(Debug, Clone)]
pub struct TimetableEditor {
    timetable: Arc<Timetable>,
    issues: Vec<TimetableIssue>,
    selection: Selection,
    pending_cell_pick: Option<PendingCellPick>,
    load_error: Option<String>,
    history: History,
    load_count: u64,
    /// why: outside the history and kept through a load, so an entry can be carried from one timetable to another.
    copied_entry: Option<CopiedEntry>,
    /// why: only how the list is shown. The stored order decides which waiting train comes on first, so sorting must not touch it.
    service_order: ServiceOrder,
}

impl Default for TimetableEditor {
    fn default() -> Self {
        Self {
            timetable: Arc::new(create_empty_timetable(0.0)),
            issues: Vec::new(),
            selection: Selection::default(),
            pending_cell_pick: None,
            load_error: None,
            history: History::default(),
            load_count: 0,
            copied_entry: None,
            service_order: ServiceOrder::Timetable,
        }
    }
}

/// The first service with the headcode, which is the one the editor shows.
fn service_in<'a>(timetable: &'a Timetable, reference: &str) -> Option<&'a Service> {
    timetable
        .services
        .iter()
        .find(|service| service.reference == reference)
}

/// Where an edit leaves the actions of the service it was made to.
#[derive(Debug, Clone, Copy)]
enum Shift<'a> {
    Stay,
    Inserted(&'a str, usize),
    Removed(&'a str, usize),
    Moved(&'a str, usize, usize),
}

impl Shift<'_> {
    /// why: none once the action is gone. An index alone would pass to whichever action took its place.
    fn place(
        self,
        from: &Timetable,
        to: &Timetable,
        reference: &str,
        index: usize,
    ) -> Option<usize> {
        let (Some(before), Some(_)) = (service_in(from, reference), service_in(to, reference))
        else {
            return Some(index);
        };
        if index >= before.actions.len() {
            return None;
        }
        match self {
            Self::Inserted(edited, at) if edited == reference => {
                Some(index + usize::from(index >= at))
            }
            Self::Removed(edited, at) if edited == reference => {
                (index != at).then(|| index - usize::from(index > at))
            }
            Self::Moved(edited, origin, target) if edited == reference => {
                Some(if index == origin {
                    target
                } else {
                    let without = index - usize::from(index > origin);
                    without + usize::from(without >= target)
                })
            }
            _ => Some(index),
        }
    }
}

fn exit_count(timetable: &Timetable, reference: &str, index: usize) -> Option<usize> {
    match service_in(timetable, reference)?.actions.get(index)? {
        Action::FinishExit(action) => Some(action.exits.len()),
        _ => None,
    }
}

fn kind_at(timetable: &Timetable, reference: &str, index: usize) -> Option<ActionKind> {
    Some(service_in(timetable, reference)?.actions.get(index)?.kind())
}

impl TimetableEditor {
    pub fn timetable(&self) -> &Arc<Timetable> {
        &self.timetable
    }

    pub fn issues(&self) -> &[TimetableIssue] {
        &self.issues
    }

    pub fn selected_ref(&self) -> Option<&str> {
        self.selection.service.as_deref()
    }

    /// The selected comment, by its place among the comments.
    pub fn selected_comment(&self) -> Option<usize> {
        self.selection.comment
    }

    pub fn selected_action(&self) -> Option<usize> {
        self.selection.action
    }

    pub fn selected_service(&self) -> Option<&Service> {
        service_in(&self.timetable, self.selected_ref()?)
    }

    pub fn pending_cell_pick(&self) -> Option<&PendingCellPick> {
        self.pending_cell_pick.as_ref()
    }

    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    pub fn set_load_error(&mut self, message: Option<String>) {
        self.load_error = message;
    }

    /// why: every edit replaces the timetable, so only this tells another timetable from a later state of the same one.
    pub fn load_count(&self) -> u64 {
        self.load_count
    }

    pub fn copied_entry(&self) -> Option<&CopiedEntry> {
        self.copied_entry.as_ref()
    }

    pub fn service_order(&self) -> ServiceOrder {
        self.service_order
    }

    pub fn set_service_order(&mut self, order: ServiceOrder) {
        self.service_order = order;
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Opens another timetable, with no steps to undo.
    pub fn load(&mut self, timetable: Arc<Timetable>, map: Option<&RailMap>) {
        self.issues = validate_timetable(&timetable, map);
        self.load_count += 1;
        self.selection = Selection {
            service: timetable.services.first().map(|s| s.reference.clone()),
            ..Selection::default()
        };
        self.timetable = timetable;
        self.pending_cell_pick = None;
        self.load_error = None;
        self.history = History::default();
        self.service_order = ServiceOrder::Timetable;
    }

    /// why: a service that is gone changes nothing, as a list made earlier can still name it.
    pub fn select_service(&mut self, reference: Option<&str>, action: Option<usize>) {
        let service = reference.and_then(|r| service_in(&self.timetable, r));
        if reference.is_some() && service.is_none() {
            return;
        }
        let action = action.filter(|&at| service.is_some_and(|s| at < s.actions.len()));
        self.selection = Selection {
            service: reference.map(str::to_owned),
            comment: None,
            action,
        };
        self.pending_cell_pick = None;
    }

    pub fn select_comment(&mut self, at: usize) {
        self.selection = Selection {
            comment: Some(at),
            ..Selection::default()
        };
        self.pending_cell_pick = None;
    }

    pub fn select_action(&mut self, index: Option<usize>) {
        self.selection.action = index;
        // why: only the selected action has a form on show, and a map click must not edit one out of sight.
        let shown = self.selection.service.as_deref();
        self.pending_cell_pick = self.pending_cell_pick.take().filter(|pick| {
            Some(pick.service_ref.as_str()) == shown && Some(pick.action_index) == index
        });
    }

    fn select_entry(&mut self, entry: Option<PlacedEntry<'_>>) {
        self.selection = selection_of(entry);
        self.pending_cell_pick = None;
    }

    pub fn begin_cell_pick(&mut self, pick: PendingCellPick) {
        self.pending_cell_pick = Some(pick);
    }

    pub fn cancel_cell_pick(&mut self) {
        self.pending_cell_pick = None;
    }

    pub fn complete_cell_pick(&mut self, cell: Cell, map: Option<&RailMap>) {
        let Some(pick) = self.pending_cell_pick.clone() else {
            return;
        };
        self.edit_service(&pick.service_ref, map, Shift::Stay, |service| {
            if let Some(action) = service.actions.get_mut(pick.action_index) {
                edits::fill_cell(action, &pick, cell);
            }
        });
        self.pending_cell_pick = None;
    }

    /// why: every edit goes through here, so the issue list cannot describe a timetable that is gone.
    fn commit(&mut self, next: Timetable, map: Option<&RailMap>, shift: Shift<'_>) {
        if self.history.record(&self.timetable, &next) {
            let from = std::mem::replace(&mut self.timetable, Arc::new(next));
            self.selection.action =
                self.selection
                    .action
                    .and_then(|index| match self.selection.service.as_deref() {
                        Some(reference) => shift.place(&from, &self.timetable, reference, index),
                        None => Some(index),
                    });
            self.pending_cell_pick = self
                .pending_cell_pick
                .take()
                .and_then(|pick| pick_after(pick, &from, &self.timetable, shift));
        }
        self.revalidate(map);
    }

    /// why: the map changed, so the issues must be recomputed without touching the timetable.
    pub fn revalidate(&mut self, map: Option<&RailMap>) {
        self.issues = validate_timetable(&self.timetable, map);
    }

    /// why: leaving a field ends its step, so coming back to it later starts another.
    pub fn end_field_edit(&mut self) {
        self.history.end_field_edit();
    }

    pub fn undo(&mut self, map: Option<&RailMap>) {
        if let Some(timetable) = self.history.undo(&self.timetable) {
            self.go_to(timetable, map);
        }
    }

    pub fn redo(&mut self, map: Option<&RailMap>) {
        if let Some(timetable) = self.history.redo(&self.timetable) {
            self.go_to(timetable, map);
        }
    }

    fn go_to(&mut self, timetable: Arc<Timetable>, map: Option<&RailMap>) {
        self.selection = selection_after(&self.timetable, &timetable, &self.selection);
        self.timetable = timetable;
        // why: the action the pick was for may be gone, or in another place.
        self.pending_cell_pick = None;
        self.revalidate(map);
    }

    fn selected_place(&self) -> Option<usize> {
        entries_of(&self.timetable)
            .iter()
            .position(|entry| self.selection.holds(entry))
    }
}

/// why: the edit may take away the action the pick was for, or change it to a kind with no such cell.
fn pick_after(
    pick: PendingCellPick,
    from: &Timetable,
    to: &Timetable,
    shift: Shift<'_>,
) -> Option<PendingCellPick> {
    let at = shift.place(from, to, &pick.service_ref, pick.action_index)?;
    let kind = kind_at(to, &pick.service_ref, at)?;
    // why: the action arrives whole, so which exit went cannot always be told, and the number may now be another's.
    let lost_exit = pick.exit_index.is_some()
        && exit_count(to, &pick.service_ref, at)
            < exit_count(from, &pick.service_ref, pick.action_index);
    let same_kind = Some(kind) == kind_at(from, &pick.service_ref, pick.action_index);
    (same_kind && !lost_exit).then_some(PendingCellPick {
        action_index: at,
        ..pick
    })
}

#[cfg(test)]
mod tests;
