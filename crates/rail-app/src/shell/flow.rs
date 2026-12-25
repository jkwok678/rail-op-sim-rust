//! Changing what is open and what is done with it: showing what was opened,
//! resuming, a new railway, the mode and the questions before work is lost.

use std::sync::Arc;

use gpui_kit::{prelude::*, *};
use rail_core::{
    map::{RailMap, connectivity::connectivity_report},
    timetable::{Severity, Timetable, TimetableIssue, create_empty_timetable},
};
use rail_editor::Editor;
use rail_session::{
    documents::{DocumentFileFormat, OperateBlocked, check_operate, railway_blocked},
    saves::{AppMode, OpenedSave, session_lost_message},
    session::SessionStatus,
};
use rail_sim::snapshot::EngineSnapshot;

use super::{
    NEW_RAILWAY_NAME, RailwayDocument, Shell, TimetableDocument, replace_dialog, started, title,
    tutorial::TutorialStart,
};
use crate::railos_import::ImportNotice;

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
    pub(super) map: Arc<RailMap>,
    pub(super) document: RailwayDocument,
}

pub(super) struct NewTimetable {
    pub(super) timetable: Arc<Timetable>,
    pub(super) document: TimetableDocument,
}

impl NewTimetable {
    /// why: an empty document has no encoding of its own, so the user's stays.
    pub(super) fn empty(format: DocumentFileFormat) -> Self {
        Self {
            timetable: Arc::new(create_empty_timetable(0.0)),
            document: TimetableDocument { format, path: None },
        }
    }
}

/// What is about to be shown.
pub(super) struct Opened {
    pub(super) ask: Ask,
    /// What is opened had a session that cannot be resumed.
    pub(super) session_lost: bool,
    pub(super) railway: Option<Railway>,
    pub(super) timetable: Option<NewTimetable>,
    /// Where the player is to end up, if it is open to them.
    pub(super) mode: AppMode,
    pub(super) snapshot: Option<Arc<EngineSnapshot>>,
    /// Read from files the player chose, so what is wrong with the timetable is said.
    pub(super) from_files: bool,
    pub(super) import_notice: Option<ImportNotice>,
    pub(super) start_tutorial: Option<TutorialStart>,
}

/// Where it is said that something could not be read.
#[derive(Clone, Copy)]
pub(super) enum FailureAt {
    Window,
    Timetable,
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

pub(super) fn asks(name: &str, operate: bool) -> Ask {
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

pub(super) fn blocked_by(editor: &Editor, timetable: &Timetable) -> Option<OperateBlocked> {
    // why: the editor keeps its report, so an unfinished railway costs nothing to refuse.
    railway_blocked(editor.report()).or_else(|| check_operate(editor.map(), timetable).err())
}

/// why: a file can be read and still fail the rules. Operate only says "fix the
/// errors", so this names the first one.
fn describe_loaded_issues(issues: &[TimetableIssue]) -> Option<String> {
    let mut errors = issues
        .iter()
        .filter(|issue| issue.severity == Severity::Error);
    let first = errors.next()?;
    let more = errors.count();
    let (how_many, and_more) = if more == 0 {
        ("an error".to_owned(), String::new())
    } else {
        (
            format!("{} errors", more + 1),
            format!(" (and {more} more)"),
        )
    };
    Some(format!(
        "Timetable loaded with {how_many}, so Operate is unavailable: {}{and_more}",
        first.message
    ))
}

impl Shell {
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
        let mode = record.mode;
        let lost = stored_session
            && mode == AppMode::Operate
            && (operate.is_none()
                || check_operate(&documents.railway, &documents.timetable).is_err());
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
            timetable: Some(NewTimetable {
                timetable: documents.timetable,
                document: TimetableDocument {
                    format: documents.save_format,
                    path: None,
                },
            }),
            mode,
            snapshot: operate,
            from_files: false,
            import_notice: None,
            start_tutorial: None,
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
        let format = self.app.read(cx).settings().save_format;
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
                    format,
                    path: None,
                },
            }),
            timetable: Some(NewTimetable::empty(format)),
            mode: AppMode::Railway,
            snapshot: None,
            from_files: false,
            import_notice: None,
            start_tutorial: None,
        };
        self.show(opened, window, cx);
    }

    /// Starts a timetable from the welcome screen, on the railway at hand.
    pub(super) fn new_timetable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let offer = self
            .saver
            .as_ref()
            .and_then(|saver| saver.read(cx).boot_offer());
        let app = self.app.read(cx);
        let format = app.settings().save_format;
        // why: a railway on offer to resume is the player's, though it is not open yet.
        let (railway, blocked) = match offer {
            Some(offer) => {
                let map = Arc::clone(&offer.documents.railway);
                let blocked = railway_blocked(&connectivity_report(&map));
                let document = RailwayDocument {
                    name: offer.documents.name.clone(),
                    format: offer.documents.save_format,
                    path: None,
                };
                (Some(Railway { map, document }), blocked)
            }
            None => (None, railway_blocked(app.editor().read(cx).report())),
        };
        if let Some(blocked) = blocked {
            self.set_problem(Some(blocked.to_string().into()), cx);
            return;
        }
        let opened = Opened {
            ask: Ask::Replace {
                title: "Clear the timetable?".to_owned(),
                confirm: "Remove all services",
            },
            session_lost: false,
            timetable: Some(NewTimetable::empty(format)),
            railway,
            mode: AppMode::Timetable,
            snapshot: None,
            from_files: false,
            import_notice: None,
            start_tutorial: None,
        };
        self.show(opened, window, cx);
    }

    pub(super) fn clear_timetable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        let opened = Opened {
            ask: Ask::Replace {
                title: "Clear the timetable?".to_owned(),
                confirm: "Remove all services",
            },
            session_lost: false,
            railway: None,
            timetable: Some(NewTimetable::empty(app.settings().save_format)),
            mode: app.mode(),
            snapshot: None,
            from_files: false,
            import_notice: None,
            start_tutorial: None,
        };
        self.show(opened, window, cx);
    }

    /// The work that showing `opened` would lose, and the documents it is in,
    /// for copies of them to be kept.
    fn at_stake(&self, opened: &Opened, cx: &App) -> replace_dialog::AtStake {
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
        let timetable = offer.map_or_else(
            || Arc::clone(app.timetable().read(cx).timetable()),
            |offer| Arc::clone(&offer.documents.timetable),
        );
        let lost = replace_dialog::at_stake(
            // why: a railway that stays is not lost.
            opened
                .railway
                .as_ref()
                .is_some_and(|railway| !Arc::ptr_eq(&railway.map, &map))
                .then_some(map.as_ref()),
            opened.timetable.is_some().then_some(timetable.as_ref()),
            time,
        );
        replace_dialog::AtStake {
            lost,
            map,
            timetable,
        }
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
            let at_stake = self.at_stake(&opened, cx);
            if !at_stake.lost.is_empty() {
                let prompt = replace_dialog::Prompt {
                    title: title.clone(),
                    confirm,
                    at_stake,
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
        if let Some(NewTimetable {
            timetable,
            document,
        }) = opened.timetable
        {
            self.app
                .update(cx, |app, _| app.timetable_document = document);
            self.edit_timetable(cx, |held, map| held.load(timetable, map));
        }
        if opened.from_files {
            self.edit_timetable(cx, |timetable, _| {
                let problem = describe_loaded_issues(timetable.issues());
                timetable.set_load_error(problem);
            });
        }
        self.app.update(cx, |app, cx| {
            app.set_problem(lost, cx);
            app.set_home_open(false, cx);
            app.set_saves_open(false, cx);
        });
        let refused = self.refusal(opened.mode, cx).is_some();
        self.blocked_notice = refused.then_some(opened.mode);
        self.import_notice = opened.import_notice;
        let mode = if refused {
            AppMode::Railway
        } else {
            opened.mode
        };
        // why: clear any prior lesson before entering so switching documents never leaves stale guidance.
        self.tutorial.end();
        self.enter(mode, opened.snapshot, window, cx);
        if !refused && let Some(start) = opened.start_tutorial {
            self.activate_tutorial(start, cx);
        }
        if let (Some(saver), Some(restored)) = (&self.saver, restored) {
            saver.update(cx, |saver, cx| saver.restored(&restored, cx));
        }
        cx.notify();
    }

    /// Why `mode` cannot be taken up.
    pub(super) fn refusal(&mut self, mode: AppMode, cx: &App) -> Option<OperateBlocked> {
        match mode {
            AppMode::Railway => None,
            AppMode::Timetable => railway_blocked(self.app.read(cx).editor().read(cx).report()),
            AppMode::Operate => self.gate(cx),
        }
    }

    /// Takes up `mode`, which has been found open to the player. Entering
    /// operate starts a session, and leaving it ends it.
    pub(super) fn enter(
        &mut self,
        mode: AppMode,
        snapshot: Option<Arc<EngineSnapshot>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mode != AppMode::Operate {
            self.end_session(cx);
        }
        self.tutorial.on_mode_change(mode);
        let before = self.app.read(cx).mode();
        if before != mode {
            // why: each mode's panel starts shown.
            self.panel_hidden = false;
        }
        if before == AppMode::Timetable && mode != AppMode::Timetable {
            // why: the map must not wait for a click on behalf of an editor that is gone.
            self.edit_timetable(cx, |timetable, _| {
                timetable.cancel_cell_pick();
                timetable.end_field_edit();
            });
        }
        self.edit(cx, |editor| {
            editor.set_editable(mode == AppMode::Railway);
        });
        self.app.update(cx, |app, cx| app.enter_mode(mode, cx));
        self.timetable_panel_for(mode, window, cx);
        self.follow_pick(cx);
        if mode == AppMode::Operate && self.operating.is_none() {
            self.start_session(snapshot, window, cx);
        }
        self.set_menus(cx);
    }

    pub(super) fn request_mode(
        &mut self,
        mode: AppMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        if self.question.is_some() || app.mode() == mode {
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
        let refused = self.refusal(mode, cx).is_some();
        self.blocked_notice = refused.then_some(mode);
        if !refused {
            self.enter(mode, None, window, cx);
        }
        cx.notify();
    }
}
