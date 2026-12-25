//! What the whole window knows, and what its panels ask of it.

use std::{path::PathBuf, rc::Rc};

use gpui_kit::{Context, Entity, EventEmitter, SharedString, WeakEntity};
use rail_core::map::connectivity::ConnectivityReport;
use rail_session::{
    documents::{RailwayFile, TimetableFile},
    messages::RequestId,
    saves::OpenedSave,
    session::Session,
};

use crate::{
    operate::{self, Engines, Silent, Sound},
    railway::Source,
    saving::Saver,
    settings::Settings,
};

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
}

pub struct AppModel {
    pub(super) settings: Settings,
    pub(super) settings_path: Option<PathBuf>,
    pub(super) session: Option<Entity<Session>>,
    pub(super) railway: Option<(RailwayFile, Rc<ConnectivityReport>)>,
    pub(super) timetable: Option<TimetableFile>,
    home_open: bool,
    saves_open: bool,
    shortcuts_open: bool,
    asking: bool,
    saver: Option<WeakEntity<Saver>>,
    problem: Option<SharedString>,
    /// Where the next session's engine comes from. Tests put their own here.
    pub engines: Engines,
    pub sound: Rc<dyn Sound>,
}

impl EventEmitter<AppEvent> for AppModel {}

impl Default for AppModel {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            settings_path: None,
            session: None,
            railway: None,
            timetable: None,
            home_open: false,
            saves_open: false,
            shortcuts_open: false,
            asking: false,
            saver: None,
            problem: None,
            engines: operate::engine_threads(),
            sound: Rc::new(Silent),
        }
    }
}

impl AppModel {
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

    pub fn railway(&self) -> Option<&RailwayFile> {
        self.railway.as_ref().map(|(file, _)| file)
    }

    pub fn timetable(&self) -> Option<&TimetableFile> {
        self.timetable.as_ref()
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

    pub fn open(&mut self, source: Source, cx: &mut Context<Self>) {
        cx.emit(AppEvent::Open(source));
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
