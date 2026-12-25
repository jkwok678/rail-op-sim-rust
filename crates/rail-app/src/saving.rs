//! The saves of one window: the autosave, the offer to resume it, and the file work of both.
//!
//! why: every read and write is a background task that waits for the one before,
//! so they reach the disk one at a time and in the order they were asked for.
//! Two copies of the app can share a folder: the store takes a lock file for
//! each operation, and a write that finds another's stamp on the documents
//! writes its own again, so a session is never left with the wrong railway.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use futures::{FutureExt as _, channel::oneshot, future::Shared};
use gpui_kit::{App, AppContext as _, Context, Entity, EntityId, Subscription, Task};
use rail_core::timetable::Timetable;
use rail_session::{
    autosave::{Autosave, Revisions},
    documents::DocumentFileFormat,
    saves::{
        AUTOSAVE_ID, AUTOSAVE_NAME, AppMode, OpenedSave, SaveContents, SaveError, SaveRecord,
        SaveStore, SavedDocuments,
    },
    session::{Session, SessionStatus},
};
use rail_sim::snapshot::EngineSnapshot;

use crate::shell::{AppModel, Shell, is_empty_timetable};

/// What tells one state of the documents from another.
struct Documents {
    /// Of the editor's railway.
    revision: u64,
    timetable: Arc<Timetable>,
    format: DocumentFileFormat,
    name: String,
}

impl PartialEq for Documents {
    fn eq(&self, other: &Self) -> bool {
        // why: an edit makes a new timetable, so which one it is tells without comparing them.
        self.revision == other.revision
            && Arc::ptr_eq(&self.timetable, &other.timetable)
            && self.format == other.format
            && self.name == other.name
    }
}

/// What the autosave last saw of the app, to tell whether anything has moved.
struct Seen {
    documents: Documents,
    mode: AppMode,
    session: Option<EntityId>,
    snapshot: Option<Arc<EngineSnapshot>>,
    failed: bool,
}

/// What a save of the present moment holds.
pub struct Present {
    pub mode: AppMode,
    pub documents: SavedDocuments,
    pub snapshot: Option<Arc<EngineSnapshot>>,
    pub session_failed: bool,
}

pub struct Saver {
    app: Entity<AppModel>,
    store: SaveStore,
    autosave: Autosave,
    revisions: Revisions,
    seen: Seen,
    /// why: false until the stored autosave has been read, so nothing is applied over it unasked.
    booted: bool,
    /// The autosave found at the start, until something else is opened.
    offer: Option<Arc<OpenedSave>>,
    /// Ends when all the file work asked for so far has.
    tail: Shared<Task<()>>,
    writing: bool,
    /// Something came due while a write was still going.
    again: bool,
    timer: Task<()>,
    timer_at: Option<Instant>,
    written_at: u64,
    failure_told: bool,
    /// why: set once the window has gone, when there is nothing left to look at.
    closed: bool,
    watched: Option<(EntityId, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn documents_now(app: &AppModel, cx: &App) -> Documents {
    let document = app.document();
    Documents {
        revision: app.editor().read(cx).revision(),
        timetable: Arc::clone(app.timetable().read(cx).timetable()),
        format: document.format,
        name: document.name.clone(),
    }
}

/// The railway and timetable as they stand.
fn open_documents(app: &AppModel, cx: &App) -> SavedDocuments {
    let document = app.document();
    SavedDocuments {
        name: document.name.clone(),
        railway: Arc::clone(app.editor().read(cx).map()),
        timetable: Arc::clone(app.timetable().read(cx).timetable()),
        save_format: document.format,
    }
}

/// Whether there is nothing in a save that would be worth taking up.
fn holds_nothing(documents: &SavedDocuments) -> bool {
    let map = &documents.railway;
    map.total_track() == 0
        && map.named_locations().next().is_none()
        && map.concourses().next().is_none()
        && map.parapets().next().is_none()
        && map.texts().next().is_none()
        && map.pictures().next().is_none()
        && is_empty_timetable(&documents.timetable)
}

/// why: a session is only good on the railway and timetable it was started from.
fn session_snapshot(app: &AppModel, cx: &App) -> Option<Arc<EngineSnapshot>> {
    let session = app.session()?.read(cx);
    let source = session.source();
    (Arc::ptr_eq(&source.map, app.editor().read(cx).map())
        && Arc::ptr_eq(&source.timetable, app.timetable().read(cx).timetable()))
    .then(|| session.snapshot.clone())
    .flatten()
}

fn same_snapshot(a: Option<&Arc<EngineSnapshot>>, b: Option<&Arc<EngineSnapshot>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

impl Saver {
    /// Keeps the saves of the window `shell` in `folder`, starting with a read
    /// of the autosave there.
    pub fn new(
        folder: PathBuf,
        app: Entity<AppModel>,
        shell: &Entity<Shell>,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = app.read(cx).editor().clone();
        let timetable = app.read(cx).timetable().clone();
        let subscriptions = vec![
            cx.observe(&app, |this, _, cx| this.note(cx)),
            cx.observe(&editor, |this, _, cx| this.note(cx)),
            cx.observe(&timetable, |this, _, cx| this.note(cx)),
            // why: the window is closing, and the session is still here to be written.
            cx.observe_release(shell, |this, _, cx| this.close(cx)),
        ];
        let saver = cx.entity();
        // why: the app's own list holds the saver until it quits, so a write outlives the window.
        App::on_app_quit(cx, move |cx| saver.update(cx, |saver, cx| saver.flush(cx))).detach();
        // why: what is there at the start is not a change, and must not be written over the offer.
        let seen = {
            let app = app.read(cx);
            Seen {
                documents: documents_now(app, cx),
                mode: app.mode(),
                session: None,
                snapshot: None,
                failed: false,
            }
        };
        let mut saver = Self {
            app,
            store: SaveStore::new(folder),
            autosave: Autosave::new(Revisions::default()),
            revisions: Revisions::default(),
            seen,
            booted: false,
            offer: None,
            tail: Task::ready(()).shared(),
            writing: false,
            again: false,
            timer: Task::ready(()),
            timer_at: None,
            written_at: 0,
            failure_told: false,
            closed: false,
            watched: None,
            _subscriptions: subscriptions,
        };
        saver.boot(cx);
        saver
    }

    fn boot(&mut self, cx: &mut Context<Self>) {
        let read = self.files(cx, |store| store.read_or_set_aside(AUTOSAVE_ID));
        cx.spawn(async move |this, cx| {
            let read = read.await;
            // why: this fails only once the app has gone.
            let _ = this.update(cx, |this, cx| {
                this.booted = true;
                match read {
                    Ok(Ok(Some(save))) => {
                        let app = this.app.read(cx);
                        // why: what has been done meanwhile is newer than the save.
                        if app.editor().read(cx).revision() == 0
                            && is_empty_timetable(app.timetable().read(cx).timetable())
                            && !holds_nothing(&save.documents)
                        {
                            this.written_at = save.record.updated_at;
                            this.offer = Some(Arc::new(save));
                        }
                    }
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(aside)) => {
                        let message = format!(
                            "Your last session could not be read. {} It has been kept in {}.",
                            aside.problem,
                            aside.kept_at.display()
                        );
                        this.app
                            .update(cx, |app, cx| app.set_problem(Some(message.into()), cx));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether the stored autosave has been read.
    pub fn booted(&self) -> bool {
        self.booted
    }

    /// The autosave found at the start, while it is still on offer.
    pub fn boot_offer(&self) -> Option<&Arc<OpenedSave>> {
        self.offer.as_ref()
    }

    /// What there is to resume: the autosave found at the start, or else the
    /// last good state of a session that has stopped.
    pub fn offer(&self, cx: &App) -> Option<Arc<OpenedSave>> {
        self.offer.clone().or_else(|| self.stopped_session(cx))
    }

    fn stopped_session(&self, cx: &App) -> Option<Arc<OpenedSave>> {
        let app = self.app.read(cx);
        let session = app.session()?.read(cx);
        if session.status != SessionStatus::Error {
            return None;
        }
        let snapshot = session_snapshot(app, cx)?;
        let documents = open_documents(app, cx);
        Some(Arc::new(OpenedSave {
            record: SaveRecord {
                id: AUTOSAVE_ID.to_owned(),
                name: AUTOSAVE_NAME.to_owned(),
                created_at: self.written_at,
                updated_at: self.written_at,
                mode: AppMode::Operate,
                documents_at: 0,
            },
            documents,
            operate: Some(snapshot),
            stored_session: true,
        }))
    }

    /// Hands over what is on offer, to be opened. Give it to [`Saver::restored`] once it is.
    pub fn take_offer(&mut self, cx: &mut Context<Self>) -> Option<Arc<OpenedSave>> {
        cx.notify();
        self.offer.take()
    }

    /// The autosave has been opened, so what is there now is what is stored.
    pub fn restored(&mut self, taken: &OpenedSave, cx: &mut Context<Self>) {
        self.see(cx);
        self.autosave
            .restored(taken.record.documents_at, self.revisions);
        self.timer = Task::ready(());
        self.timer_at = None;
    }

    /// Something else has been opened, so the old session is no longer on offer.
    pub fn forget_offer(&mut self, cx: &mut Context<Self>) {
        if self.offer.take().is_some() {
            cx.notify();
        }
    }

    /// What a save made now would hold, unless there is nothing to save. The
    /// session still on offer counts as the present, as nothing has been opened
    /// in its place.
    pub fn present(&self, cx: &App) -> Option<Present> {
        if let Some(offer) = &self.offer {
            return Some(Present {
                mode: offer.record.mode,
                documents: offer.documents.clone(),
                snapshot: offer.operate.clone(),
                session_failed: false,
            });
        }
        let app = self.app.read(cx);
        let documents = open_documents(app, cx);
        (!holds_nothing(&documents)).then(|| Present {
            mode: app.mode(),
            documents,
            snapshot: session_snapshot(app, cx),
            session_failed: app
                .session()
                .is_some_and(|session| session.read(cx).status == SessionStatus::Error),
        })
    }

    /// Does `job` with the store, off the main thread and after the work before it.
    pub fn files<R: Send + 'static>(
        &mut self,
        cx: &App,
        job: impl FnOnce(&SaveStore) -> R + Send + 'static,
    ) -> oneshot::Receiver<R> {
        let (done, result) = oneshot::channel();
        let before = self.tail.clone();
        let store = self.store.clone();
        self.tail = cx
            .background_spawn(async move {
                before.await;
                // why: a caller that has gone does not want the answer, and the work is still done.
                let _ = done.send(job(&store));
            })
            .shared();
        result
    }

    fn watch_session(&mut self, session: Option<&Entity<Session>>, cx: &mut Context<Self>) {
        let id = session.map(Entity::entity_id);
        if self.watched.as_ref().map(|(watched, _)| *watched) == id {
            return;
        }
        self.watched = session.map(|session| {
            let subscription = cx.observe(session, |this, _, cx| this.note(cx));
            (session.entity_id(), subscription)
        });
    }

    /// Counts what has changed since it was last looked at.
    fn see(&mut self, cx: &mut Context<Self>) {
        let session = self.app.read(cx).session().cloned();
        self.watch_session(session.as_ref(), cx);
        let app = self.app.read(cx);
        let documents = documents_now(app, cx);
        if self.seen.documents != documents {
            self.revisions.documents += 1;
            self.seen.documents = documents;
        }
        let mode = app.mode();
        let held = session.as_ref().map(|session| session.read(cx));
        let id = session.as_ref().map(Entity::entity_id);
        let snapshot = held.and_then(|session| session.snapshot.clone());
        let failed = held.is_some_and(|session| session.status == SessionStatus::Error);
        if mode != self.seen.mode
            || id != self.seen.session
            || failed != self.seen.failed
            || !same_snapshot(snapshot.as_ref(), self.seen.snapshot.as_ref())
        {
            self.revisions.place += 1;
            self.seen.mode = mode;
            self.seen.session = id;
            self.seen.snapshot = snapshot;
            self.seen.failed = failed;
        }
    }

    /// Looks at what the app holds now, and sets the clock going if it has moved.
    fn note(&mut self, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.see(cx);
        self.autosave
            .note(cx.background_executor().now(), self.revisions);
        self.wait(cx);
    }

    /// why: one timer for the moment a save is due, and none while nothing changes.
    fn wait(&mut self, cx: &mut Context<Self>) {
        let at = self.autosave.deadline();
        if at == self.timer_at {
            return;
        }
        self.timer_at = at;
        let Some(at) = at else {
            self.timer = Task::ready(());
            return;
        };
        let delay = at.saturating_duration_since(cx.background_executor().now());
        let timer = cx.background_executor().timer(delay);
        self.timer = cx.spawn(async move |this, cx| {
            timer.await;
            // why: this fails only once the app has gone.
            let _ = this.update(cx, |this, cx| {
                this.timer_at = None;
                if this.writing {
                    this.again = true;
                } else if this.autosave.due(cx.background_executor().now()) {
                    this.write(false, cx);
                }
            });
        });
    }

    /// Writes the autosave. With `whole` the documents go in whatever is known
    /// to be stored, for a write that follows one not yet answered.
    fn write(&mut self, whole: bool, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        let documents = open_documents(app, cx);
        let mode = app.mode();
        // why: a session that has stopped keeps its last good state, so it can still be resumed.
        let snapshot = session_snapshot(app, cx);
        let known = self.autosave.clone();
        let written = self.files(cx, move |store| {
            store.write(AUTOSAVE_ID, AUTOSAVE_NAME, |stored| {
                let documents = (whole || known.needs_documents(stored)).then_some(documents);
                SaveContents::new(mode, false, snapshot, documents)
            })
        });
        if whole {
            return;
        }
        self.writing = true;
        cx.spawn(async move |this, cx| {
            let Ok(written) = written.await else { return };
            // why: this fails only once the app has gone.
            let _ = this.update(cx, |this, cx| this.written(written, cx));
        })
        .detach();
    }

    fn written(&mut self, written: Result<u64, SaveError>, cx: &mut Context<Self>) {
        self.writing = false;
        match written {
            Ok(stamp) => {
                self.autosave.saved(stamp);
                self.written_at = now_ms();
                self.failure_told = false;
            }
            Err(error) => {
                self.autosave.failed();
                // why: told once, or a full disk would bring the message back every few seconds.
                if !self.failure_told {
                    self.failure_told = true;
                    let message = format!("Autosave failed. {error}");
                    self.app
                        .update(cx, |app, cx| app.set_problem(Some(message.into()), cx));
                }
            }
        }
        if std::mem::take(&mut self.again) && !self.closed && self.autosave.flush() {
            self.write(false, cx);
        }
    }

    /// Writes at once what is waiting to be written. The future ends when all
    /// the file work has.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> Shared<Task<()>> {
        if !self.closed {
            self.note(cx);
            let pending = self.again || self.autosave.deadline().is_some();
            self.timer = Task::ready(());
            self.timer_at = None;
            if self.writing {
                if pending {
                    self.write(true, cx);
                }
            } else if self.autosave.flush() {
                self.write(false, cx);
            }
        }
        self.tail.clone()
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        // why: the write goes on by itself, and `tail` is what a quit waits for.
        drop(self.flush(cx));
        self.closed = true;
        self.watched = None;
        // why: ends the engine of a window nobody can see.
        self.app.update(cx, |app, _| app.drop_session());
    }
}
