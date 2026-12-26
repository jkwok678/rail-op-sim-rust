//! What the whole window knows, and what its panels ask of it.

use std::{path::PathBuf, rc::Rc, sync::Arc};

use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, SharedString, WeakEntity,
};
use rail_core::{
    map::{MapPiece, RailMap, connectivity::connectivity_report},
    timetable::Timetable,
};
use rail_editor::{Editor, timetable::TimetableEditor};
use rail_session::{
    documents::{
        DocumentFileFormat, OperateBlocked, piece_from_text, piece_to_text, railway_blocked,
    },
    messages::RequestId,
    saves::{AppMode, OpenedSave},
    session::Session,
    tutorials::LessonId,
};

use crate::{
    operate::{self, Engines, Silent, Sound},
    railway::Source,
    saving::Saver,
    settings::Settings,
};

/// What a railway that has not come from a file is called.
pub const NEW_RAILWAY_NAME: &str = "New railway";

/// Asked of the window, or said by it, for whoever listens.
pub enum AppEvent {
    /// Show the system's file dialog and open what is picked.
    ChooseFiles,
    Open(Source),
    /// Take up a save that has been read, resuming its session if it has one.
    Resume(Box<OpenedSave>),
    /// Take up what [`Saver::offer`] has to resume.
    ResumeLast,
    /// The player has closed the welcome screen without choosing.
    CloseHome,
    /// The answer to the session's `refresh_snapshot`.
    SnapshotReady(RequestId),
    /// Go to another mode, if it is open to the player.
    SetMode(AppMode),
    /// Start an empty railway and timetable.
    NewRailway,
    /// Start an empty timetable on the railway that is open, or on offer to resume.
    NewTimetable,
    /// Open the railway in these files and start an empty timetable on it.
    NewTimetableOn(Vec<PathBuf>),
    /// Write the railway to its file, asking for one with `choose`.
    SaveRailway {
        choose: bool,
    },
    /// Start an interactive tutorial lesson.
    StartTutorial(LessonId),
}

/// What is known of the open railway that the editor does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailwayDocument {
    pub name: String,
    pub format: DocumentFileFormat,
    /// The file Save writes to.
    pub path: Option<PathBuf>,
}

impl Default for RailwayDocument {
    fn default() -> Self {
        Self {
            name: NEW_RAILWAY_NAME.to_owned(),
            format: DocumentFileFormat::Yaml,
            path: None,
        }
    }
}

/// What is known of the open timetable that its editor does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimetableDocument {
    pub format: DocumentFileFormat,
    /// The file Save writes to.
    pub path: Option<PathBuf>,
}

impl Default for TimetableDocument {
    fn default() -> Self {
        Self {
            format: DocumentFileFormat::Yaml,
            path: None,
        }
    }
}

/// Whether there is nothing in a timetable to lose or to keep.
pub(crate) fn is_empty_timetable(timetable: &Timetable) -> bool {
    timetable.services.is_empty() && timetable.comments.is_empty()
}

/// The railway under the open session, which cannot change while it is operated.
pub struct Operated {
    pub map: Arc<RailMap>,
}

pub struct AppModel {
    pub(super) settings: Settings,
    pub(super) settings_path: Option<PathBuf>,
    pub(super) session: Option<Entity<Session>>,
    pub(super) operated: Option<Operated>,
    pub(super) document: RailwayDocument,
    pub(super) timetable_document: TimetableDocument,
    editor: Entity<Editor>,
    timetable: Entity<TimetableEditor>,
    /// The railway's revision that the timetable was last checked against.
    checked: u64,
    mode: AppMode,
    home_open: bool,
    saves_open: bool,
    shortcuts_open: bool,
    asking: bool,
    saver: Option<WeakEntity<Saver>>,
    problem: Option<SharedString>,
    /// The last piece this window put on the clipboard or took from it.
    known_piece: Option<String>,
    /// Where the next session's engine comes from. Tests put their own here.
    pub engines: Engines,
    pub sound: Rc<dyn Sound>,
}

impl EventEmitter<AppEvent> for AppModel {}

impl AppModel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|_| Editor::default());
        cx.observe(&editor, Self::check_timetable).detach();
        Self {
            settings: Settings::default(),
            settings_path: None,
            session: None,
            operated: None,
            document: RailwayDocument::default(),
            timetable_document: TimetableDocument::default(),
            checked: 0,
            editor,
            timetable: cx.new(|_| TimetableEditor::default()),
            mode: AppMode::Railway,
            home_open: false,
            saves_open: false,
            shortcuts_open: false,
            asking: false,
            saver: None,
            problem: None,
            known_piece: None,
            engines: operate::engine_threads(),
            sound: Rc::new(Silent),
        }
    }

    /// The railway being edited, which is the one truth of it.
    pub fn editor(&self) -> &Entity<Editor> {
        &self.editor
    }

    /// The timetable being edited, which is the one truth of it.
    pub fn timetable(&self) -> &Entity<TimetableEditor> {
        &self.timetable
    }

    pub fn timetable_document(&self) -> &TimetableDocument {
        &self.timetable_document
    }

    /// why: the editor also tells of hovering and selecting, which change no problem.
    fn check_timetable(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) {
        let editor = editor.read(cx);
        let revision = editor.revision();
        if revision == self.checked {
            return;
        }
        self.checked = revision;
        let map = Arc::clone(editor.map());
        self.timetable.update(cx, |timetable, cx| {
            timetable.revalidate(Some(&map));
            cx.notify();
        });
    }

    pub fn mode(&self) -> AppMode {
        self.mode
    }

    /// Asks for another mode. The window may refuse it, or ask first.
    pub fn set_mode(&mut self, mode: AppMode, cx: &mut Context<Self>) {
        cx.emit(AppEvent::SetMode(mode));
    }

    pub(super) fn enter_mode(&mut self, mode: AppMode, cx: &mut Context<Self>) {
        if self.mode != mode {
            self.mode = mode;
            cx.notify();
        }
    }

    pub fn document(&self) -> &RailwayDocument {
        &self.document
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The session being operated, if one is open.
    pub fn session(&self) -> Option<&Entity<Session>> {
        self.session.as_ref()
    }

    /// Lets go of the session of a window that has closed, which ends its engine.
    pub(crate) fn drop_session(&mut self) {
        self.session = None;
    }

    /// The railway being operated, if a session is open.
    pub fn railway(&self) -> Option<&Operated> {
        self.operated.as_ref()
    }

    pub fn home_open(&self) -> bool {
        self.home_open
    }

    pub fn saves_open(&self) -> bool {
        self.saves_open
    }

    pub fn shortcuts_open(&self) -> bool {
        self.shortcuts_open
    }

    /// Whether a question about losing work is waiting for its answer.
    pub fn asking(&self) -> bool {
        self.asking
    }

    pub(super) fn set_asking(&mut self, asking: bool, cx: &mut Context<Self>) {
        self.asking = asking;
        cx.notify();
    }

    /// Where saves are kept, or `None` when this computer cannot store them.
    pub fn saver(&self) -> Option<Entity<Saver>> {
        self.saver.as_ref()?.upgrade()
    }

    pub(super) fn set_saver(&mut self, saver: &Entity<Saver>, cx: &mut Context<Self>) {
        self.saver = Some(saver.downgrade());
        cx.notify();
    }

    /// Why the last thing asked for could not be done.
    pub fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    pub fn set_problem(&mut self, problem: Option<SharedString>, cx: &mut Context<Self>) {
        self.problem = problem;
        cx.notify();
    }

    pub fn set_home_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.home_open = open;
        cx.notify();
    }

    pub fn set_saves_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.saves_open = open;
        cx.notify();
    }

    pub fn set_shortcuts_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.shortcuts_open = open;
        cx.notify();
    }

    /// Changes the settings and remembers them.
    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let before = self.settings;
        change(&mut self.settings);
        if self.settings == before {
            return;
        }
        if let Some(path) = &self.settings_path {
            // why: a setting that cannot be remembered still works until the app closes.
            let _ = self.settings.save(path);
        }
        cx.notify();
    }

    /// Reads the settings from `path`, and keeps them there from now on.
    pub fn remember_settings(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.settings = Settings::load(&path);
        self.settings_path = Some(path);
        cx.notify();
    }

    /// Picks up the selected area and puts it on the clipboard too.
    pub fn cut(&mut self, cx: &mut Context<Self>) {
        let piece = self.editor.update(cx, |editor, cx| {
            cx.notify();
            editor.cut_selection()
        });
        if let Some(piece) = piece {
            self.write_piece(&piece, cx);
        }
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let piece = self.editor.update(cx, |editor, cx| {
            cx.notify();
            editor.copy_selection()
        });
        if let Some(piece) = piece {
            self.write_piece(&piece, cx);
        }
    }

    /// Picks up what another window copied, or else what was copied here.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        let foreign = text
            .filter(|text| Some(text) != self.known_piece.as_ref())
            .and_then(|text| {
                let piece = piece_from_text(&text)?;
                self.known_piece = Some(text);
                Some(piece)
            });
        self.editor.update(cx, |editor, cx| {
            editor.paste(foreign);
            cx.notify();
        });
    }

    /// why: a turned piece is not a new copy, so it must not replace what has
    /// been copied elsewhere since.
    pub fn rewrite_piece(&mut self, piece: &MapPiece, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if text.is_some() && text == self.known_piece {
            self.write_piece(piece, cx);
        }
    }

    fn write_piece(&mut self, piece: &MapPiece, cx: &mut Context<Self>) {
        if let Some(text) = piece_to_text(piece) {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            self.known_piece = Some(text);
        }
    }

    pub fn new_railway(&mut self, cx: &mut Context<Self>) {
        cx.emit(AppEvent::NewRailway);
    }

    pub fn new_timetable(&mut self, cx: &mut Context<Self>) {
        cx.emit(AppEvent::NewTimetable);
    }

    pub fn new_timetable_on(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        cx.emit(AppEvent::NewTimetableOn(paths));
    }

    /// The track elements of the railway a new timetable would be written for,
    /// or why it cannot have one.
    ///
    /// why: a railway on offer to resume is the player's, though it is not open yet.
    pub fn railway_at_hand(&self, cx: &App) -> Result<usize, OperateBlocked> {
        let offered = self.saver().and_then(|saver| {
            let offer = saver.read(cx).boot_offer()?;
            Some(connectivity_report(&offer.documents.railway))
        });
        let report = match &offered {
            Some(report) => report,
            None => self.editor.read(cx).report(),
        };
        railway_blocked(report).map_or(Ok(report.total), Err)
    }

    pub fn save_railway(&mut self, choose: bool, cx: &mut Context<Self>) {
        cx.emit(AppEvent::SaveRailway { choose });
    }

    pub fn open(&mut self, source: Source, cx: &mut Context<Self>) {
        cx.emit(AppEvent::Open(source));
    }

    pub fn start_tutorial(&mut self, lesson: LessonId, cx: &mut Context<Self>) {
        cx.emit(AppEvent::StartTutorial(lesson));
    }

    pub fn choose_files(&mut self, cx: &mut Context<Self>) {
        cx.emit(AppEvent::ChooseFiles);
    }

    pub fn resume(&mut self, save: OpenedSave, cx: &mut Context<Self>) {
        cx.emit(AppEvent::Resume(Box::new(save)));
    }

    pub fn resume_last(&mut self, cx: &mut Context<Self>) {
        cx.emit(AppEvent::ResumeLast);
    }

    pub fn close_home(&mut self, cx: &mut Context<Self>) {
        cx.emit(AppEvent::CloseHome);
    }

    /// Opens the welcome screen over whatever is open.
    pub fn show_home(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        self.set_home_open(true, cx);
    }
}
