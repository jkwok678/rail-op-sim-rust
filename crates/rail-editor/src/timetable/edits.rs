//! The changes an author makes to a timetable.

use rail_core::{
    map::RailMap,
    timetable::{
        Action, Cell, MoveDirection, Repeat, Service, ServiceOrder, SimTime, Timetable,
        TimetableEntry, TrainSpec, create_default_train_spec, creates_train, entries_in_order,
        entries_of, expand_repeats, insert_entry_below, move_entry, shift_service, with_entries,
    },
};

use super::{CopiedEntry, PendingCellPick, PickField, Shift, TimetableEditor, service_in};

/// why: counts up from 1A01, the way a working timetable numbers its trains.
fn next_service_ref(timetable: &Timetable) -> String {
    (1..1000)
        .map(|n| format!("1A{n:02}"))
        .find(|reference| service_in(timetable, reference).is_none())
        .unwrap_or_else(|| format!("1A{}", timetable.services.len()))
}

/// why: in the same edit as the action, so that undo takes both away.
fn add_train_for(action: &Action, service: &mut Service) {
    if creates_train(action) && service.train.is_none() {
        service.train = Some(create_default_train_spec());
    }
}

/// why: a mismatched kind is left untouched. The action changed under the
/// gesture, and writing a `rear` onto a stop would be worse than doing nothing.
pub(super) fn fill_cell(action: &mut Action, pick: &PendingCellPick, cell: Cell) {
    match (action, pick.field) {
        (Action::StartNew(a), PickField::Rear) => a.rear = cell,
        (Action::StartNew(a), PickField::Front) => a.front = cell,
        (Action::StartNewShuttle(a), PickField::Rear) => a.rear = cell,
        (Action::StartNewShuttle(a), PickField::Front) => a.front = cell,
        (Action::FinishExit(a), PickField::Exit) => {
            match pick.exit_index.and_then(|at| a.exits.get_mut(at)) {
                Some(exit) => *exit = cell,
                None => a.exits.push(cell),
            }
        }
        _ => {}
    }
}

impl TimetableEditor {
    /// why: only the first match, which is the one the editor shows, so renaming it separates two services loaded with one headcode.
    pub(super) fn edit_service(
        &mut self,
        reference: &str,
        map: Option<&RailMap>,
        shift: Shift<'_>,
        change: impl FnOnce(&mut Service),
    ) {
        let mut next = Timetable::clone(&self.timetable);
        if let Some(service) = next.services.iter_mut().find(|s| s.reference == reference) {
            change(service);
        }
        self.commit(next, map, shift);
    }

    /// Adds an empty service at the end and selects it.
    pub fn add_service(&mut self, map: Option<&RailMap>, reference: Option<&str>) -> String {
        let reference = reference.map_or_else(|| next_service_ref(&self.timetable), str::to_owned);
        let service = Service {
            reference: reference.clone(),
            description: None,
            train: None,
            actions: Vec::new(),
            repeat: None,
        };
        let next = with_entries(
            &self.timetable,
            entries_of(&self.timetable)
                .into_iter()
                .map(|e| e.entry)
                .chain([TimetableEntry::Service(&service)]),
        );
        self.commit(next, map, Shift::Stay);
        self.select_service(Some(&reference), None);
        reference
    }

    /// why: a loaded timetable can hold two services with one headcode, so `at` says which of them to remove.
    pub fn remove_service(&mut self, reference: &str, map: Option<&RailMap>, at: Option<usize>) {
        let shown = self
            .timetable
            .services
            .iter()
            .position(|s| s.reference == reference);
        let Some(index) = at.or(shown) else {
            return;
        };
        let next = with_entries(
            &self.timetable,
            entries_of(&self.timetable)
                .into_iter()
                .filter(|e| !matches!(e.entry, TimetableEntry::Service(_)) || e.at != index)
                .map(|e| e.entry),
        );
        self.commit(next, map, Shift::Stay);
        // why: deleting some other service must not throw the user out of the one they are editing, even when the two share a headcode.
        if self.selection.service.as_deref() == Some(reference) && Some(index) == shown {
            self.selection.service = None;
            self.selection.action = None;
        }
    }

    pub fn set_reference(&mut self, reference: &str, renamed: &str, map: Option<&RailMap>) {
        // why: a service is found by its headcode, so two sharing one would be edited and deleted as one.
        if renamed != reference && service_in(&self.timetable, renamed).is_some() {
            return;
        }
        self.edit_service(reference, map, Shift::Stay, |service| {
            renamed.clone_into(&mut service.reference);
        });
        // why: a rename moves the selection with the service being edited.
        if self.selection.service.as_deref() == Some(reference) {
            self.selection.service = Some(renamed.to_owned());
        }
    }

    pub fn set_description(&mut self, reference: &str, text: &str, map: Option<&RailMap>) {
        self.edit_service(reference, map, Shift::Stay, |service| {
            service.description = Some(text.to_owned());
        });
    }

    pub fn set_train(&mut self, reference: &str, train: Option<TrainSpec>, map: Option<&RailMap>) {
        self.edit_service(reference, map, Shift::Stay, |service| service.train = train);
    }

    pub fn set_repeat(&mut self, reference: &str, repeat: Option<Repeat>, map: Option<&RailMap>) {
        self.edit_service(reference, map, Shift::Stay, |service| {
            service.repeat = repeat
        });
    }

    /// Moves every time of a service. Gives the time that stopped it, when one did.
    pub fn shift_service(
        &mut self,
        reference: &str,
        seconds: f64,
        map: Option<&RailMap>,
    ) -> Option<SimTime> {
        let shifted = match shift_service(service_in(&self.timetable, reference)?, seconds) {
            Ok(shifted) => shifted,
            Err(refused) => return Some(refused.time),
        };
        // why: shifting a service with one time looks like typing in that field, so without these it would join the edit before or after it.
        self.end_field_edit();
        self.edit_service(reference, map, Shift::Stay, |service| *service = shifted);
        self.end_field_edit();
        None
    }

    pub fn expand_repeats(&mut self, reference: &str, map: Option<&RailMap>) {
        if let Some(next) = expand_repeats(&self.timetable, reference) {
            self.commit(next, map, Shift::Stay);
        }
    }

    fn insert_entry(&mut self, entry: TimetableEntry<'_>, map: Option<&RailMap>) {
        let added = insert_entry_below(&self.timetable, self.selected_place(), entry);
        self.commit(added.timetable.clone(), map, Shift::Stay);
        self.select_entry(entries_of(&added.timetable).get(added.at).copied());
    }

    /// Puts a new service below the selected entry, under a free headcode, and selects it.
    pub fn insert_service(&mut self, service: &Service, map: Option<&RailMap>) {
        self.insert_entry(TimetableEntry::Service(service), map);
    }

    pub fn add_comment(&mut self, map: Option<&RailMap>) {
        self.insert_entry(TimetableEntry::Comment(""), map);
    }

    pub fn update_comment(&mut self, at: usize, text: &str, map: Option<&RailMap>) {
        let next = with_entries(
            &self.timetable,
            entries_of(&self.timetable).into_iter().map(|e| {
                if e.at == at && matches!(e.entry, TimetableEntry::Comment(_)) {
                    TimetableEntry::Comment(text)
                } else {
                    e.entry
                }
            }),
        );
        self.commit(next, map, Shift::Stay);
    }

    pub fn remove_comment(&mut self, at: usize, map: Option<&RailMap>) {
        let next = with_entries(
            &self.timetable,
            entries_of(&self.timetable)
                .into_iter()
                .filter(|e| !matches!(e.entry, TimetableEntry::Comment(_)) || e.at != at)
                .map(|e| e.entry),
        );
        self.commit(next, map, Shift::Stay);
        self.selection.comment = match self.selection.comment {
            Some(selected) if selected == at => None,
            Some(selected) if selected > at => Some(selected - 1),
            kept => kept,
        };
    }

    pub fn cut_entry(&mut self, map: Option<&RailMap>) {
        let Some(at) = self.selected_place() else {
            return;
        };
        let mut entries = entries_of(&self.timetable);
        if at >= entries.len() {
            return;
        }
        let cut = entries.remove(at);
        self.copied_entry = Some(CopiedEntry::from(cut.entry));
        let next = with_entries(&self.timetable, entries.into_iter().map(|e| e.entry));
        self.commit(next, map, Shift::Stay);
        // why: the one stored above, even in a sorted list, so that pasting straight away puts it back.
        let timetable = self.timetable.clone();
        self.select_entry(entries_of(&timetable).get(at.saturating_sub(1)).copied());
    }

    pub fn copy_entry(&mut self) {
        let entries = entries_of(&self.timetable);
        if let Some(placed) = self.selected_place().and_then(|at| entries.get(at)) {
            self.copied_entry = Some(CopiedEntry::from(placed.entry));
        }
    }

    pub fn paste_entry(&mut self, map: Option<&RailMap>) {
        if let Some(copied) = self.copied_entry.clone() {
            self.insert_entry(copied.entry(), map);
        }
    }

    /// Moves the selected entry one place in the stored list.
    pub fn move_entry(&mut self, direction: MoveDirection, map: Option<&RailMap>) {
        let Some(from) = self.selected_place() else {
            return;
        };
        let Some(moved) = move_entry(&self.timetable, from, direction) else {
            return;
        };
        // why: passing a heading changes one number, which looks like typing, so without these a second move would join the first.
        self.end_field_edit();
        self.commit(moved, map, Shift::Stay);
        self.end_field_edit();
        let to = match direction {
            MoveDirection::Up => from.saturating_sub(1),
            MoveDirection::Down => from + 1,
        };
        if let Some(placed) = entries_of(&self.timetable).get(to)
            && matches!(placed.entry, TimetableEntry::Comment(_))
        {
            self.selection.comment = Some(placed.at);
        }
    }

    /// Stores the services in the order the list shows them.
    pub fn keep_service_order(&mut self, map: Option<&RailMap>) {
        let next = with_entries(
            &self.timetable,
            entries_in_order(&self.timetable, self.service_order)
                .into_iter()
                .map(|e| e.entry),
        );
        self.commit(next, map, Shift::Stay);
        self.service_order = ServiceOrder::Timetable;
    }

    /// Puts an action at `index`, or at the end.
    pub fn add_action(
        &mut self,
        reference: &str,
        action: Action,
        map: Option<&RailMap>,
        index: Option<usize>,
    ) {
        let Some(service) = service_in(&self.timetable, reference) else {
            return;
        };
        let end = service.actions.len();
        let at = index.map_or(end, |index| index.min(end));
        self.edit_service(reference, map, Shift::Inserted(reference, at), |service| {
            add_train_for(&action, service);
            service.actions.insert(at, action);
        });
    }

    pub fn update_action(
        &mut self,
        reference: &str,
        index: usize,
        action: Action,
        map: Option<&RailMap>,
    ) {
        self.edit_service(reference, map, Shift::Stay, |service| {
            add_train_for(&action, service);
            if let Some(old) = service.actions.get_mut(index) {
                *old = action;
            }
        });
    }

    pub fn remove_action(&mut self, reference: &str, index: usize, map: Option<&RailMap>) {
        self.edit_service(
            reference,
            map,
            Shift::Removed(reference, index),
            |service| {
                if index < service.actions.len() {
                    service.actions.remove(index);
                }
            },
        );
    }

    pub fn move_action(&mut self, reference: &str, from: usize, to: usize, map: Option<&RailMap>) {
        let Some(service) = service_in(&self.timetable, reference) else {
            return;
        };
        let count = service.actions.len();
        if from >= count {
            return;
        }
        let target = to.min(count - 1);
        let shift = Shift::Moved(reference, from, target);
        self.edit_service(reference, map, shift, |service| {
            let moved = service.actions.remove(from);
            service.actions.insert(target, moved);
        });
    }

    pub fn set_start_time(&mut self, start_time: SimTime, map: Option<&RailMap>) {
        let mut next = Timetable::clone(&self.timetable);
        next.start_time = start_time;
        self.commit(next, map, Shift::Stay);
    }

    pub fn set_title(&mut self, title: &str, map: Option<&RailMap>) {
        let mut next = Timetable::clone(&self.timetable);
        next.title = Some(title.to_owned());
        self.commit(next, map, Shift::Stay);
    }
}
