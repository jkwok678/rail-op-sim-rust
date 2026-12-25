//! Changing what is open and what is done with it: opening, resuming, a new
//! railway, the mode, the questions before work is lost, and the railway's file.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{prelude::*, *};
use rail_core::{
    map::RailMap,
    timetable::{Timetable, create_empty_timetable},
};
use rail_editor::Editor;
use rail_session::{
    documents::{DocumentFileFormat, OperateBlocked, TimetableFile, check_operate, encode_railway},
    saves::{AppMode, OpenedSave, session_lost_message},
    session::SessionStatus,
};
use rail_sim::snapshot::EngineSnapshot;

use super::{APP_NAME, NEW_RAILWAY_NAME, RailwayDocument, Shell, replace_dialog, started};
use crate::{
    railway::{self, OpenError, Source},
    settings::write_atomic,
};

/// Whether opening something first asks about the work it replaces.
pub(super) enum Ask {
    Replace {
        title: String,
        confirm: &'static str,
    },
    /// The last session is being taken up again, so nothing is replaced.
    Restoring,
}

pub(super) struct Railway {
    map: Arc<RailMap>,
    document: RailwayDocument,
}

/// What is about to be shown.
pub(super) struct Opened {
    ask: Ask,
    /// What is opened had a session that cannot be resumed.
    session_lost: bool,
    railway: Option<Railway>,
    /// `Some(None)` leaves no timetable at all.
    timetable: Option<Option<TimetableFile>>,
    /// Where the player is to end up, if it is open to them.
    mode: AppMode,
    snapshot: Option<Arc<EngineSnapshot>>,
}

/// What waits for the player to say yes or no.
pub(super) enum Question {
    Replace {
        prompt: replace_dialog::Prompt,
        opened: Box<Opened>,
    },
    /// Leaving a session that has started.
    Leave(AppMode),
}

fn asks(name: &str, operate: bool) -> Ask {
    let (verb, confirm) = if operate {
        ("Operate", "Replace and operate")
    } else {
        ("Open", "Replace and open")
    };
    Ask::Replace {
        title: format!("{verb} {name}?"),
        confirm,
    }
}

/// Why the railway and timetable cannot be operated.
fn check(map: &RailMap, timetable: Option<&TimetableFile>) -> Option<OperateBlocked> {
    match timetable {
        Some(file) => check_operate(map, &file.timetable).err(),
        None => check_operate(map, &create_empty_timetable(0.0)).err(),
    }
}

pub(super) fn blocked_by(
    editor: &Editor,
    timetable: Option<&TimetableFile>,
) -> Option<OperateBlocked> {
    // why: the editor keeps its report, so an unfinished railway costs nothing to refuse.
    let report = editor.report();
    if !report.complete {
        return Some(if report.total == 0 {
            OperateBlocked::NoRailway
        } else {
            OperateBlocked::Unfinished
        });
    }
    check(editor.map(), timetable)
}

/// A file's format by its name, or else the one the railway had.
fn format_for(path: &Path, otherwise: DocumentFileFormat) -> DocumentFileFormat {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    match extension.as_deref() {
        Some("json") => DocumentFileFormat::Json,
        Some("yaml" | "yml") => DocumentFileFormat::Yaml,
        _ => otherwise,
    }
}

fn extension(format: DocumentFileFormat) -> &'static str {
    match format {
        DocumentFileFormat::Json => "json",
        DocumentFileFormat::Yaml => "yaml",
    }
}

fn title(name: &str) -> String {
    format!("{name} \u{2014} {APP_NAME}")
}

impl Shell {
    /// Loads off the main thread and shows what was opened. If it cannot be
    /// loaded, what is open stays and the reason is shown.
    pub fn open(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        let held_map = Arc::clone(app.editor().read(cx).map());
        let held_timetable = app.timetable().cloned();
        self.load(window, cx, move || {
            let loaded = railway::load(&source)?;
            let map = loaded
                .railway
                .as_ref()
                .map_or(&held_map, |railway| &railway.file.map);
            let timetable = loaded.timetable.as_ref().or(held_timetable.as_ref());
            let name = loaded.railway.as_ref().map(|railway| &railway.file.name);
            // why: a railway opened by itself is there to be worked on.
            let wanted = if loaded.timetable.is_some() {
                AppMode::Operate
            } else {
                AppMode::Railway
            };
            let operate = loaded.timetable.is_some()
                && (name.is_some() || matches!(source, Source::Scenario { .. }))
                && check(map, timetable).is_none();
            let name = name
                .or(loaded.timetable.as_ref().map(|file| &file.name))
                .map_or("", String::as_str);
            Ok(Opened {
                ask: asks(name, operate),
                session_lost: false,
                mode: wanted,
                snapshot: None,
                timetable: loaded.timetable.map(Some),
                railway: loaded.railway.map(|railway| Railway {
                    map: railway.file.map,
                    document: RailwayDocument {
                        name: railway.file.name,
                        format: railway.file.format,
                        path: railway.path,
                    },
                }),
            })
        });
    }

    /// Takes up a save, resuming its session if it has one.
    pub(super) fn resume(
        &mut self,
        save: OpenedSave,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // why: the player of a named save has been told already, before it was opened.
        let restoring = matches!(ask, Ask::Restoring);
        let OpenedSave {
            record,
            documents,
            operate,
            stored_session,
        } = save;
        let mode = match record.mode {
            AppMode::Operate => AppMode::Operate,
            AppMode::Railway | AppMode::Timetable => AppMode::Railway,
        };
        let timetable = TimetableFile {
            name: documents.name.clone(),
            timetable: documents.timetable,
            format: documents.save_format,
        };
        let empty =
            timetable.timetable.services.is_empty() && timetable.timetable.comments.is_empty();
        let timetable = (!empty).then_some(timetable);
        let lost = stored_session
            && mode == AppMode::Operate
            && (operate.is_none() || check(&documents.railway, timetable.as_ref()).is_some());
        let opened = Opened {
            ask,
            session_lost: restoring && lost,
            railway: Some(Railway {
                map: documents.railway,
                document: RailwayDocument {
                    name: documents.name,
                    format: documents.save_format,
                    path: None,
                },
            }),
            timetable: Some(timetable),
            mode,
            snapshot: operate,
        };
        self.show(opened, window, cx);
    }

    pub(super) fn resume_named(
        &mut self,
        save: OpenedSave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ask = Ask::Replace {
            title: format!("Open \u{201c}{}\u{201d}?", save.record.name),
            confirm: "Replace and open",
        };
        self.resume(save, ask, window, cx);
    }

    pub(super) fn resume_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let offer = self
            .saver
            .as_ref()
            .and_then(|saver| saver.read(cx).offer(cx));
        if let Some(offer) = offer {
            self.resume(offer.as_ref().clone(), Ask::Restoring, window, cx);
        }
    }

    pub(super) fn new_railway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opened = Opened {
            ask: Ask::Replace {
                title: "Start a new railway?".to_owned(),
                confirm: "Start new railway",
            },
            session_lost: false,
            railway: Some(Railway {
                map: Arc::new(RailMap::new()),
                document: RailwayDocument {
                    name: NEW_RAILWAY_NAME.to_owned(),
                    format: self.app.read(cx).document().format,
                    path: None,
                },
            }),
            timetable: Some(None),
            mode: AppMode::Railway,
            snapshot: None,
        };
        self.show(opened, window, cx);
    }

    /// The work that showing `opened` would lose, and the railway of it to keep a copy of.
    fn at_stake(&self, opened: &Opened, cx: &App) -> (Vec<(&'static str, String)>, Arc<RailMap>) {
        let offer = self
            .saver
            .as_ref()
            .and_then(|saver| saver.read(cx).boot_offer());
        let app = self.app.read(cx);
        let session = app
            .session()
            .and_then(|session| session.read(cx).view.as_ref())
            .and_then(|view| started(view.time, view.run));
        // why: a saved session still on offer to resume is lost just as a live one is.
        let time = session.or_else(|| {
            let snapshot = offer?.operate.as_ref()?;
            started(snapshot.state.time, snapshot.state.run)
        });
        let map = offer.map_or_else(
            || Arc::clone(app.editor().read(cx).map()),
            |offer| Arc::clone(&offer.documents.railway),
        );
        let timetable: Option<&Timetable> = offer
            .map(|offer| offer.documents.timetable.as_ref())
            .or_else(|| app.timetable().map(|file| file.timetable.as_ref()));
        let lost = replace_dialog::at_stake(
            opened.railway.is_some().then_some(map.as_ref()),
            timetable.filter(|_| opened.timetable.is_some()),
            time,
        );
        (lost, map)
    }

    pub(super) fn keep_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let replacing = matches!(self.question.take(), Some(Question::Replace { .. }));
        let offered = self
            .saver
            .as_ref()
            .is_some_and(|saver| saver.read(cx).boot_offer().is_some());
        self.app.update(cx, |app, cx| {
            app.set_asking(false, cx);
            // why: a file given at the start may have been turned down, and the way back is from there.
            if replacing && offered && !app.saves_open() {
                app.set_home_open(true, cx);
            }
        });
        self.focus.focus(window, cx);
    }

    pub(super) fn answer_yes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.question.take() else {
            return;
        };
        self.app.update(cx, |app, cx| app.set_asking(false, cx));
        match question {
            Question::Replace { opened, .. } => self.apply(*opened, window, cx),
            Question::Leave(mode) => self.go(mode, window, cx),
        }
        self.focus.focus(window, cx);
    }

    fn load(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        load: impl FnOnce() -> Result<Opened, OpenError> + Send + 'static,
    ) {
        self.loading = cx.spawn_in(window, async move |this, cx| {
            let loaded = cx.background_spawn(async move { load() }).await;
            // why: this fails only once the window has gone, when there is nothing to show.
            let _ = this.update_in(cx, |this, window, cx| match loaded {
                Ok(opened) => this.show(opened, window, cx),
                Err(error) => this.set_problem(Some(error.to_string().into()), cx),
            });
        });
    }

    /// Shows what was loaded, once the player agrees to what that replaces.
    pub(super) fn show(&mut self, opened: Opened, window: &mut Window, cx: &mut Context<Self>) {
        // why: before the autosave is read there is no telling what would be lost.
        if self
            .saver
            .as_ref()
            .is_some_and(|saver| !saver.read(cx).booted())
        {
            self.held = Some(opened);
            return;
        }
        if let Ask::Replace { title, confirm } = &opened.ask {
            let (lost, map) = self.at_stake(&opened, cx);
            if !lost.is_empty() {
                let prompt = replace_dialog::Prompt {
                    title: title.clone(),
                    confirm,
                    lost,
                    map,
                    status: None,
                };
                self.question = Some(Question::Replace {
                    prompt,
                    opened: Box::new(opened),
                });
                self.app.update(cx, |app, cx| app.set_asking(true, cx));
                cx.notify();
                return;
            }
        }
        self.apply(opened, window, cx);
    }

    fn apply(&mut self, opened: Opened, window: &mut Window, cx: &mut Context<Self>) {
        let restored = self.saver.as_ref().and_then(|saver| {
            saver.update(cx, |saver, cx| match opened.ask {
                Ask::Restoring => saver.take_offer(cx),
                Ask::Replace { .. } => {
                    saver.forget_offer(cx);
                    None
                }
            })
        });
        let lost = opened.session_lost.then(|| {
            let name = opened
                .railway
                .as_ref()
                .map_or("", |railway| &railway.document.name);
            SharedString::from(session_lost_message(name))
        });
        self.end_session(cx);
        if let Some(Railway { map, document }) = opened.railway {
            self.opened += 1;
            window.set_window_title(&title(&document.name));
            self.edit(cx, |editor| {
                editor.load(map);
                editor.problem = None;
            });
            self.map.update(cx, |map, cx| map.go_home(cx));
            self.shown_problem = None;
            self.app.update(cx, |app, _| app.document = document);
        }
        self.app.update(cx, |app, cx| {
            if let Some(timetable) = opened.timetable {
                app.timetable = timetable;
            }
            app.set_problem(lost, cx);
            app.set_home_open(false, cx);
            app.set_saves_open(false, cx);
        });
        let refused = opened.mode == AppMode::Operate && self.blocked(cx).is_some();
        self.blocked_notice = refused;
        let mode = if refused {
            AppMode::Railway
        } else {
            opened.mode
        };
        self.enter(mode, opened.snapshot, window, cx);
        if let (Some(saver), Some(restored)) = (&self.saver, restored) {
            saver.update(cx, |saver, cx| saver.restored(&restored, cx));
        }
        cx.notify();
    }

    /// Takes up `mode`, which has been found open to the player. Entering
    /// operate starts a session, and leaving it ends it.
    fn enter(
        &mut self,
        mode: AppMode,
        snapshot: Option<Arc<EngineSnapshot>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mode != AppMode::Operate {
            self.end_session(cx);
        }
        self.edit(cx, |editor| {
            editor.set_editable(mode == AppMode::Railway);
        });
        self.app.update(cx, |app, cx| app.enter_mode(mode, cx));
        if mode == AppMode::Operate && self.operating.is_none() {
            self.start_session(snapshot, window, cx);
        }
    }

    pub(super) fn request_mode(
        &mut self,
        mode: AppMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        if self.question.is_some() || app.mode() == mode || mode == AppMode::Timetable {
            return;
        }
        // why: a session that errored has nothing left worth confirming. Its engine is gone.
        let under_way = app.session().is_some_and(|session| {
            let session = session.read(cx);
            session.status != SessionStatus::Error
                && session
                    .view
                    .as_ref()
                    .is_some_and(|view| started(view.time, view.run).is_some())
        });
        if under_way {
            self.question = Some(Question::Leave(mode));
            self.app.update(cx, |app, cx| app.set_asking(true, cx));
            cx.notify();
            return;
        }
        self.go(mode, window, cx);
    }

    fn go(&mut self, mode: AppMode, window: &mut Window, cx: &mut Context<Self>) {
        self.blocked_notice = mode == AppMode::Operate && self.gate(cx).is_some();
        if !self.blocked_notice {
            self.enter(mode, None, window, cx);
        }
        cx.notify();
    }

    /// Writes the railway to its file, asking for one with `choose` or when it has none.
    pub(super) fn save_railway(
        &mut self,
        choose: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        if app.mode() != AppMode::Railway {
            return;
        }
        let document = app.document().clone();
        // why: taken now, so that what is opened while the file is picked is not written instead.
        let map = Arc::clone(app.editor().read(cx).map());
        let held = document.path.clone().filter(|_| !choose);
        self.write_railway(map, &document, held, true, window, cx);
    }

    /// Keeps a copy of the railway that a question says will be lost.
    pub(super) fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Question::Replace { prompt, .. }) = &self.question else {
            return;
        };
        let map = Arc::clone(&prompt.map);
        let mut document = self.app.read(cx).document().clone();
        document.path = None;
        self.write_railway(map, &document, None, false, window, cx);
    }

    /// Writes `map` to `held`, or to a file asked for. With `keep` it becomes the
    /// railway's file.
    fn write_railway(
        &mut self,
        map: Arc<RailMap>,
        document: &RailwayDocument,
        held: Option<PathBuf>,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let format = document.format;
        let chosen = held.is_none().then(|| {
            let folder = document
                .path
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .or_else(dirs::document_dir)
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| PathBuf::from("."));
            let name = document
                .path
                .as_deref()
                .and_then(Path::file_name)
                .map_or_else(
                    || format!("railway.{}", extension(format)),
                    |name| name.to_string_lossy().into_owned(),
                );
            cx.prompt_for_new_path(&folder, Some(&name))
        });
        let opened = self.opened;
        let before = std::mem::replace(&mut self.writing, Task::ready(()));
        self.writing = cx.spawn_in(window, async move |this, cx| {
            // why: two writes of one file at once would spoil each other.
            before.await;
            let path = match (held, chosen) {
                (Some(path), _) => Ok(Some(path)),
                (None, Some(chosen)) => match chosen.await {
                    Ok(Ok(path)) => Ok(path),
                    Ok(Err(error)) => Err(error.to_string()),
                    Err(_) => Ok(None),
                },
                (None, None) => Ok(None),
            };
            let written = match path {
                Ok(None) => return,
                Err(error) => Err(error),
                Ok(Some(path)) => {
                    let format = format_for(&path, format);
                    cx.background_spawn(async move {
                        let text = encode_railway(&map, format)?;
                        write_atomic(&path, text.as_bytes()).map_err(|error| error.to_string())?;
                        Ok::<_, String>((path, format))
                    })
                    .await
                }
            };
            // why: this fails only once the window has gone.
            let _ = this.update_in(cx, |this, window, cx| {
                this.written(written, keep && opened == this.opened, window, cx);
            });
        });
    }

    fn written(
        &mut self,
        written: Result<(PathBuf, DocumentFileFormat), String>,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match written {
            Ok((path, format)) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(Question::Replace { prompt, .. }) = &mut self.question {
                    prompt.status = Some(format!(
                        "Saved {name}. Check you have the file before you continue."
                    ));
                }
                if keep {
                    window.set_window_title(&title(&name));
                    self.app.update(cx, |app, cx| {
                        app.document = RailwayDocument {
                            name,
                            format,
                            path: Some(path),
                        };
                        cx.notify();
                    });
                }
                self.set_problem(None, cx);
            }
            Err(error) => {
                let message = format!("Nothing was saved. {error}");
                if let Some(Question::Replace { prompt, .. }) = &mut self.question {
                    prompt.status = Some(message.clone());
                }
                self.set_problem(Some(message.into()), cx);
            }
        }
        cx.notify();
    }
}
