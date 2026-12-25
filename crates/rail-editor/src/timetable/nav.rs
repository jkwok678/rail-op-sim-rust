//! Stepping through services and problems, and what the buttons and keys may do.

use rail_core::{
    map::RailMap,
    timetable::{
        MoveDirection, ServiceOrder, TimetableEntry, TimetableIssue, entries_of, services_in_order,
    },
};

use super::{CopiedEntry, TimetableEditor};

/// What the service list's buttons say and allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceToolbar {
    /// "service" or "comment", for what would be cut or copied.
    pub noun: &'static str,
    pub paste_noun: &'static str,
    pub sorted: bool,
    pub can_copy: bool,
    pub can_paste: bool,
    pub can_move_up: bool,
    pub can_move_down: bool,
}

/// why: wraps, so the list is a loop. One service already selected has nowhere
/// to go; a selection that names a service no longer in the list counts as none.
fn step_service<'a>(
    refs: &[&'a str],
    selected: Option<&str>,
    direction: MoveDirection,
) -> Option<&'a str> {
    let index = selected.and_then(|selected| refs.iter().position(|r| *r == selected));
    let Some(index) = index else {
        return match direction {
            MoveDirection::Down => refs.first(),
            MoveDirection::Up => refs.last(),
        }
        .copied();
    };
    if refs.len() == 1 {
        return None;
    }
    let step = match direction {
        MoveDirection::Down => 1,
        MoveDirection::Up => refs.len() - 1,
    };
    refs.get((index + step) % refs.len()).copied()
}

/// why: scoped to the selected service, because that is the list on screen.
/// With nothing selected the key may change service. The current row is skipped
/// and the search wraps.
fn next_issue_target<'a>(
    issues: &'a [TimetableIssue],
    service: Option<&str>,
    action: Option<usize>,
) -> Option<&'a TimetableIssue> {
    let scoped = |issue: &&TimetableIssue| {
        service.is_none_or(|service| issue.service_ref.as_deref() == Some(service))
    };
    let here = |issue: &TimetableIssue| {
        issue.service_ref.as_deref() == service && issue.action_index == action
    };
    // why: prefer a problem further down. Falling off the end wraps.
    let later = issues.iter().filter(scoped).find(|issue| {
        if here(issue) {
            return false;
        }
        match action {
            Some(action) if service.is_some() => issue.action_index.is_some_and(|at| at > action),
            _ => true,
        }
    });
    later.or_else(|| issues.iter().filter(scoped).find(|issue| !here(issue)))
}

/// why: none at either end and when nothing is selected, matching the disabled buttons.
fn move_action_to(count: usize, index: Option<usize>, direction: MoveDirection) -> Option<usize> {
    let index = index?;
    let to = match direction {
        MoveDirection::Up => index.checked_sub(1)?,
        MoveDirection::Down => index + 1,
    };
    (to < count).then_some(to)
}

impl TimetableEditor {
    /// Selects the service before or after the selected one, as the list shows them.
    pub fn step_selected_service(&mut self, direction: MoveDirection) {
        let refs: Vec<&str> = services_in_order(&self.timetable.services, self.service_order)
            .iter()
            .map(|placed| placed.service.reference.as_str())
            .collect();
        if let Some(next) = step_service(&refs, self.selected_ref(), direction).map(str::to_owned) {
            self.select_service(Some(&next), None);
        }
    }

    pub fn can_step(&self) -> bool {
        let refs: Vec<&str> = self
            .timetable
            .services
            .iter()
            .map(|service| service.reference.as_str())
            .collect();
        [MoveDirection::Down, MoveDirection::Up]
            .into_iter()
            .any(|direction| step_service(&refs, self.selected_ref(), direction).is_some())
    }

    fn next_issue(&self) -> Option<&TimetableIssue> {
        next_issue_target(&self.issues, self.selected_ref(), self.selected_action())
    }

    pub fn can_next_issue(&self) -> bool {
        self.next_issue().is_some()
    }

    pub fn jump_to_next_issue(&mut self) {
        let Some(issue) = self.next_issue() else {
            return;
        };
        if let Some(reference) = issue.service_ref.clone() {
            self.select_service(Some(&reference), issue.action_index);
        }
    }

    fn action_move(&self, direction: MoveDirection) -> Option<usize> {
        let count = self.selected_service().map_or(0, |s| s.actions.len());
        move_action_to(count, self.selected_action(), direction)
    }

    pub fn can_move_action_up(&self) -> bool {
        self.action_move(MoveDirection::Up).is_some()
    }

    pub fn can_move_action_down(&self) -> bool {
        self.action_move(MoveDirection::Down).is_some()
    }

    pub fn move_selected_action(&mut self, direction: MoveDirection, map: Option<&RailMap>) {
        let reference = self.selection.service.clone();
        if let (Some(reference), Some(from), Some(to)) = (
            reference,
            self.selected_action(),
            self.action_move(direction),
        ) {
            self.move_action(&reference, from, to, map);
        }
    }

    /// why: the buttons and the keys both read this, so a key cannot do what its button refuses.
    pub fn service_toolbar(&self) -> ServiceToolbar {
        let sorted = self.service_order != ServiceOrder::Timetable;
        let count = entries_of(&self.timetable).len();
        let at = self.selected_place();
        let can_move = |direction| !sorted && move_action_to(count, at, direction).is_some();
        let noun = |entry: TimetableEntry<'_>| match entry {
            TimetableEntry::Service(_) => "service",
            TimetableEntry::Comment(_) => "comment",
        };
        ServiceToolbar {
            noun: if self.selection.comment.is_none() {
                "service"
            } else {
                "comment"
            },
            paste_noun: self
                .copied_entry
                .as_ref()
                .map(CopiedEntry::entry)
                .map_or("service", noun),
            sorted,
            can_copy: at.is_some(),
            can_paste: self.copied_entry.is_some(),
            can_move_up: can_move(MoveDirection::Up),
            can_move_down: can_move(MoveDirection::Down),
        }
    }
}

#[cfg(test)]
mod tests {
    use rail_core::timetable::{IssueCode, Severity};

    use super::MoveDirection::{Down, Up};
    use super::*;

    const SERVICES: [&str; 3] = ["1A01", "1A02", "1A03"];

    #[test]
    fn stepping_wraps_in_either_direction() {
        assert_eq!(step_service(&SERVICES, Some("1A03"), Down), Some("1A01"));
        assert_eq!(step_service(&SERVICES, Some("1A01"), Up), Some("1A03"));
        assert_eq!(step_service(&SERVICES, Some("1A02"), Down), Some("1A03"));
        assert_eq!(step_service(&SERVICES, Some("1A02"), Up), Some("1A01"));
    }

    #[test]
    fn stepping_with_one_service_or_no_selection() {
        assert_eq!(step_service(&["1A01"], None, Down), Some("1A01"));
        assert_eq!(step_service(&["1A01"], None, Up), Some("1A01"));
        assert_eq!(step_service(&["1A01"], Some("1A01"), Down), None);
        assert_eq!(step_service(&SERVICES, Some("9Z99"), Down), Some("1A01"));
        assert_eq!(step_service(&SERVICES, Some("9Z99"), Up), Some("1A03"));
        assert_eq!(step_service(&[], None, Down), None);
    }

    fn issue(service: &str, action_index: Option<usize>) -> TimetableIssue {
        TimetableIssue {
            severity: Severity::Error,
            code: IssueCode::NoActions,
            message: String::new(),
            service_ref: Some(service.to_owned()),
            action_index,
        }
    }

    fn target<'a>(
        issues: &'a [TimetableIssue],
        service: Option<&str>,
        action: Option<usize>,
    ) -> Option<(&'a str, Option<usize>)> {
        next_issue_target(issues, service, action)
            .map(|i| (i.service_ref.as_deref().unwrap(), i.action_index))
    }

    #[test]
    fn the_next_problem_is_the_next_one_down_in_the_selected_service() {
        let issues = [
            issue("1A01", Some(0)),
            issue("1A01", Some(0)),
            issue("1A01", Some(2)),
            issue("1A02", None),
        ];
        assert_eq!(target(&issues, None, None), Some(("1A01", Some(0))));
        assert_eq!(
            target(&issues, Some("1A01"), Some(0)),
            Some(("1A01", Some(2)))
        );
        assert_eq!(
            target(&issues, Some("1A01"), Some(2)),
            Some(("1A01", Some(0)))
        );
        assert_eq!(
            target(&issues, Some("1A01"), Some(1)),
            Some(("1A01", Some(2)))
        );
        assert_eq!(target(&issues, Some("1A03"), None), None);
    }

    #[test]
    fn a_problem_of_a_whole_service_is_found_and_the_open_row_is_not() {
        let whole = [issue("1A02", None), issue("1A01", None)];
        assert_eq!(target(&whole, None, None), Some(("1A02", None)));
        let only = [issue("1A01", Some(1))];
        assert_eq!(target(&only, Some("1A01"), Some(1)), None);
    }

    #[test]
    fn an_action_moves_within_the_list_only() {
        assert_eq!(move_action_to(3, Some(1), Up), Some(0));
        assert_eq!(move_action_to(3, Some(1), Down), Some(2));
        assert_eq!(move_action_to(3, Some(0), Up), None);
        assert_eq!(move_action_to(3, Some(2), Down), None);
        assert_eq!(move_action_to(3, None, Down), None);
    }
}
