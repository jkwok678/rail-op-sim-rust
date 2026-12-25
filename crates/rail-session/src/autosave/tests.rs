use super::*;

const AT_BOOT: Revisions = Revisions {
    documents: 0,
    place: 0,
};

fn revisions(documents: u64, place: u64) -> Revisions {
    Revisions { documents, place }
}

fn after(start: Instant, ms: u64) -> Instant {
    start + Duration::from_millis(ms)
}

#[test]
fn does_nothing_until_something_changes() {
    let now = Instant::now();
    let mut autosave = Autosave::new(AT_BOOT);
    autosave.note(now, AT_BOOT);
    assert_eq!(autosave.deadline(), None);
    assert!(!autosave.due(after(now, 5000)));
    assert!(!autosave.flush());
}

#[test]
fn saves_a_change_after_the_debounce_which_the_next_change_starts_over() {
    let now = Instant::now();
    let mut autosave = Autosave::new(AT_BOOT);
    autosave.note(now, revisions(1, 0));
    assert!(!autosave.due(after(now, 999)));
    autosave.note(after(now, 999), revisions(1, 1));
    assert!(!autosave.due(after(now, 1500)));
    assert_eq!(autosave.deadline(), Some(after(now, 1999)));
    assert!(autosave.due(after(now, 1999)));
    assert!(!autosave.due(after(now, 9999)));
}

#[test]
fn flushes_a_pending_save_at_once() {
    let mut autosave = Autosave::new(AT_BOOT);
    autosave.note(Instant::now(), revisions(0, 1));
    assert!(autosave.flush());
    assert_eq!(autosave.deadline(), None);
    assert!(!autosave.flush());
}

#[test]
fn writes_the_documents_only_when_they_are_not_already_stored() {
    let now = Instant::now();
    let mut autosave = Autosave::new(AT_BOOT);
    autosave.note(now, revisions(0, 1));
    assert!(autosave.flush());
    assert!(autosave.needs_documents(None));
    autosave.saved(10);

    autosave.note(now, revisions(0, 2));
    assert!(autosave.flush());
    assert!(!autosave.needs_documents(Some(10)));
    // why: another copy of the app has saved its own.
    assert!(autosave.needs_documents(Some(11)));
    assert!(autosave.needs_documents(None));
    autosave.saved(10);

    autosave.note(now, revisions(1, 2));
    assert!(autosave.flush());
    assert!(autosave.needs_documents(Some(10)));
}

#[test]
fn does_not_write_the_documents_it_has_just_restored() {
    let now = Instant::now();
    let mut autosave = Autosave::new(AT_BOOT);
    autosave.restored(7, revisions(1, 1));
    autosave.note(now, revisions(1, 1));
    assert!(!autosave.flush());
    autosave.note(now, revisions(1, 2));
    assert!(autosave.flush());
    assert!(!autosave.needs_documents(Some(7)));
}

#[test]
fn flags_a_failed_save_and_tries_it_again_with_its_documents() {
    let now = Instant::now();
    let mut autosave = Autosave::new(AT_BOOT);
    autosave.note(now, revisions(1, 0));
    assert!(autosave.due(after(now, 1000)));
    autosave.failed();
    assert!(autosave.has_failed());
    assert_eq!(autosave.deadline(), None);
    assert!(autosave.flush());
    assert!(autosave.needs_documents(None));
    autosave.saved(1);
    assert!(!autosave.has_failed());
}

#[test]
fn keeps_a_change_made_while_a_save_was_being_written() {
    let now = Instant::now();
    let mut autosave = Autosave::new(AT_BOOT);
    autosave.note(now, revisions(1, 0));
    assert!(autosave.flush());
    autosave.note(now, revisions(2, 0));
    autosave.saved(5);
    assert!(autosave.flush());
    assert!(autosave.needs_documents(Some(5)));
}
