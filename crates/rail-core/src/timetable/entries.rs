//! Services and comments as the one list they are shown in.

use super::types::{Service, Timetable, TimetableComment};

/// why: RailOS keeps services and comments in one list, so anything that changes the list works on this and each comment holds its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimetableEntry<'a> {
    Service(&'a Service),
    Comment(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedEntry<'a> {
    pub entry: TimetableEntry<'a>,
    /// why: the place among entries of the same kind, which is how the timetable stores them.
    pub at: usize,
}

/// why: an odd `above` ends up at the nearest place there is.
pub fn entries_of(timetable: &Timetable) -> Vec<PlacedEntry<'_>> {
    let mut comments: Vec<&TimetableComment> = timetable.comments.iter().collect();
    comments.sort_by_key(|comment| comment.above);
    let mut waiting = comments.into_iter().enumerate().peekable();
    let mut entries = Vec::with_capacity(timetable.services.len() + timetable.comments.len());
    for (at, service) in timetable.services.iter().enumerate() {
        while let Some((comment_at, comment)) = waiting.next_if(|(_, comment)| comment.above <= at)
        {
            entries.push(PlacedEntry {
                entry: TimetableEntry::Comment(&comment.text),
                at: comment_at,
            });
        }
        entries.push(PlacedEntry {
            entry: TimetableEntry::Service(service),
            at,
        });
    }
    entries.extend(waiting.map(|(at, comment)| PlacedEntry {
        entry: TimetableEntry::Comment(&comment.text),
        at,
    }));
    entries
}

/// The timetable with these services and comments in place of its own.
pub fn with_entries<'a>(
    timetable: &Timetable,
    entries: impl IntoIterator<Item = TimetableEntry<'a>>,
) -> Timetable {
    let mut services: Vec<Service> = Vec::new();
    let mut comments = Vec::new();
    for entry in entries {
        match entry {
            TimetableEntry::Service(service) => services.push(service.clone()),
            TimetableEntry::Comment(text) => comments.push(TimetableComment {
                text: text.to_owned(),
                above: services.len(),
            }),
        }
    }
    Timetable {
        version: timetable.version,
        title: timetable.title.clone(),
        start_time: timetable.start_time,
        services,
        comments,
    }
}
