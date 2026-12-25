//! What is selected, and where it has gone after a step through the history.

use rail_core::timetable::{PlacedEntry, Timetable, TimetableEntry, entries_of};

use super::service_in;

/// why: one entry at most is selected, so a service and a comment never are together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) service: Option<String>,
    /// why: a comment has no name of its own, so it goes by its place among the comments.
    pub(super) comment: Option<usize>,
    pub(super) action: Option<usize>,
}

impl Selection {
    pub(super) fn holds(&self, placed: &PlacedEntry<'_>) -> bool {
        match placed.entry {
            TimetableEntry::Service(service) => {
                self.service.as_deref() == Some(service.reference.as_str())
            }
            TimetableEntry::Comment(_) => self.comment == Some(placed.at),
        }
    }
}

pub(super) fn selection_of(placed: Option<PlacedEntry<'_>>) -> Selection {
    match placed {
        Some(PlacedEntry {
            entry: TimetableEntry::Service(service),
            ..
        }) => Selection {
            service: Some(service.reference.clone()),
            ..Selection::default()
        },
        Some(PlacedEntry { at, .. }) => Selection {
            comment: Some(at),
            ..Selection::default()
        },
        None => Selection::default(),
    }
}

/// Where the item at `index` is in `to`.
///
/// why: an unedited item is found wherever it went, and an edited one keeps its place. Equal
/// items cannot be told apart, so the unchanged items at either end of the list are matched first.
fn place_after<T: PartialEq>(from: &[T], to: &[T], index: usize) -> Option<usize> {
    let item = from.get(index)?;
    let shorter = from.len().min(to.len());
    let start = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let end = from
        .iter()
        .rev()
        .zip(to.iter().rev())
        .take(shorter - start)
        .take_while(|(a, b)| a == b)
        .count();
    if index < start {
        return Some(index);
    }
    if index >= from.len() - end {
        return Some(index + to.len() - from.len());
    }
    let same_length = from.len() == to.len();
    if same_length && to.get(index) == Some(item) {
        return Some(index);
    }
    let changed = to.get(start..to.len() - end).unwrap_or_default();
    changed
        .iter()
        .position(|other| other == item)
        .map(|at| start + at)
        .or(same_length.then_some(index))
}

fn entry_list<'a>(placed: &[PlacedEntry<'a>]) -> Vec<TimetableEntry<'a>> {
    placed.iter().map(|p| p.entry).collect()
}

fn comment_after(
    before: &[PlacedEntry<'_>],
    after: &[PlacedEntry<'_>],
    selected: usize,
) -> Option<usize> {
    let from = before
        .iter()
        .position(|p| p.at == selected && matches!(p.entry, TimetableEntry::Comment(_)))?;
    let to = place_after(&entry_list(before), &entry_list(after), from)?;
    after
        .get(to)
        .filter(|p| matches!(p.entry, TimetableEntry::Comment(_)))
        .map(|p| p.at)
}

/// why: the step may be in an entry that is off screen, so the editor goes to it, or the user cannot see what changed.
pub(super) fn selection_after(from: &Timetable, to: &Timetable, was: &Selection) -> Selection {
    let before = entries_of(from);
    let after = entries_of(to);
    let kept = Selection {
        service: was.service.clone(),
        comment: was
            .comment
            .and_then(|selected| comment_after(&before, &after, selected)),
        action: was.action,
    };
    let changed = after
        .iter()
        .enumerate()
        .position(|(i, p)| before.get(i).map(|b| b.entry) != Some(p.entry));
    if after.len() < before.len() {
        let had_selection = was.service.is_some() || was.comment.is_some();
        if !had_selection || after.iter().any(|p| kept.holds(p)) {
            return kept;
        }
        // why: the one above, as a cut leaves it, so a paste after undoing a paste goes back to the same place.
        let at = changed.unwrap_or(after.len());
        return selection_of(after.get(at.saturating_sub(1)).copied());
    }
    let chosen = was.service.as_deref().and_then(|r| service_in(from, r));
    let chosen_now = was.service.as_deref().and_then(|r| service_in(to, r));
    // why: expanding repeats changes linked services too, and the first of them may not be the one the author chose.
    if let (Some(chosen), Some(now)) = (chosen, chosen_now)
        && chosen != now
    {
        return Selection {
            action: was
                .action
                .and_then(|at| place_after(&chosen.actions, &now.actions, at)),
            ..kept
        };
    }
    let Some((changed, target)) = changed.and_then(|i| after.get(i).map(|t| (i, *t))) else {
        return kept;
    };
    let same_length = after.len() == before.len();
    // why: after a move, the first difference may be the neighbour that was passed, not the entry that moved.
    if same_length
        && after
            .iter()
            .all(|p| before.iter().any(|b| b.entry == p.entry))
    {
        return kept;
    }
    let source = before.get(changed).filter(|_| same_length).map(|p| p.entry);
    let action = match (target.entry, source) {
        (TimetableEntry::Service(now), Some(TimetableEntry::Service(old)))
            if was.service.as_deref() == Some(old.reference.as_str()) =>
        {
            was.action
                .and_then(|at| place_after(&old.actions, &now.actions, at))
        }
        _ => None,
    };
    Selection {
        action,
        ..selection_of(Some(target))
    }
}
