//! The window: the map and what is around it, the open documents and the session.

mod model;
mod replace_dialog;
mod shortcuts_dialog;
mod toolbar;

use std::{path::PathBuf, rc::Rc, sync::Arc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        alert::Alert,
        button::Button,
        slider::{SliderEvent, SliderState},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::{RailMap, connectivity::ConnectivityReport},
    timetable::{Cell, SimTime, Timetable},
};
use rail_session::{
    documents::{OperateBlocked, RailwayFile, SCENARIOS, TimetableFile, check_operate},
    file_stamp::FileTime,
    messages::SessionSource,
    saves::{OpenedSave, session_lost_message},
    session::{Effect, SessionStatus},
    shortcuts::{EscapeAction, EscapeContext, ShortcutId, ShortcutState, resolve_escape},
};
use rail_sim::{
    clock::SpeedStep,
    snapshot::EngineSnapshot,
    types::{RouteKind, RunState},
};

pub use model::{AppEvent, AppModel};
pub use toolbar::PAN_BUTTON_STEP;

use crate::{
    art::ArtLibrary,
    camera::{MAX_ZOOM, MIN_ZOOM, vec2},
    commands::{self, Command, Pan, Run},
    fonts,
    map_view::{MapEvent, MapView},
    menus,
    operate::{self, Operation},
    panels::{dialogs::Dialogs, operate_panel::OperatePanel, overlays, welcome::Welcome},
    railway::{self, LoadedRailway, OpenError, Source},
    saving::Saver,
    scene::MapScene,
    settings::{Settings, ThemeChoice},
    side_panel, status_bar, theme,
};

pub const APP_NAME: &str = "rail-op-sim";
/// How far one press of an arrow key moves the map, in points.
const PAN_KEY_STEP: f64 = 40.0;

/// Call once, after `gpui_kit::init`.
pub fn init(cx: &mut App) -> Result<()> {
    fonts::register(cx)?;
    theme::init(cx)?;
    commands::init(cx)
}

/// The parts of the window that last as long as one session.
struct Operating {
    operation: Operation,
    panel: Entity<OperatePanel>,
    column: Entity<overlays::Column>,
    layer: Entity<overlays::Layer>,
    dialogs: Entity<Dialogs>,
    _observe: Subscription,
}

pub struct Shell {
    app: Entity<AppModel>,
    map: Entity<MapView>,
    art: Arc<ArtLibrary>,
    focus: FocusHandle,
    welcome: Entity<Welcome>,
    saver: Option<Entity<Saver>>,
    /// What waits for the autosave to have been read before it is shown.
    held: Option<Opened>,
    /// What waits for the player to agree to lose their work.
    question: Option<(replace_dialog::Prompt, Opened)>,
    operating: Option<Operating>,
    /// Why what is open cannot be operated.
    blocked: Option<OperateBlocked>,
    panel_hidden: bool,
    shown_problem: Option<Cell>,
    slider: Entity<SliderState>,
    zoom_shown: f64,
    /// The settings the map and the menu bar were last told of.
    applied: Option<Settings>,
    /// why: a newer open replaces the task, which drops the older one.
    loading: Task<()>,
    choosing: Task<()>,
    saving: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// Whether opening something first asks about the work it replaces.
enum Ask {
    Replace {
        title: String,
        confirm: &'static str,
    },
    /// The last session is being taken up again, so nothing is replaced.
    Restoring,
}

/// What a background load hands back.
struct Opened {
    ask: Ask,
    /// What is opened had a session that cannot be resumed.
    session_lost: bool,
    railway: Option<LoadedRailway>,
    timetable: Option<TimetableFile>,
    blocked: Option<OperateBlocked>,
    snapshot: Option<Arc<EngineSnapshot>>,
}

fn started(time: SimTime, run: RunState) -> Option<SimTime> {
    (run != RunState::Prestart).then_some(time)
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

fn blocked_by(
    railway: Option<&Arc<RailMap>>,
    timetable: Option<&TimetableFile>,
) -> Option<OperateBlocked> {
    match (railway, timetable) {
        (None, _) => Some(OperateBlocked::NoRailway),
        (Some(_), None) => Some(OperateBlocked::NoTimetable),
        (Some(map), Some(file)) => check_operate(map, &file.timetable).err(),
    }
}

impl Shell {
    pub fn new(
        scene: Arc<MapScene>,
        art: Arc<ArtLibrary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let app = cx.new(|_| AppModel::default());
        let map = cx.new(|_| MapView::new(scene, art.clone()));
        let welcome = cx.new(|cx| Welcome::new(app.clone(), window, cx));
        let slider = cx.new(|_| {
            SliderState::new()
                .min(MIN_ZOOM as f32)
                .max(MAX_ZOOM as f32)
                .step(0.01)
        });
        let subscriptions = vec![
            cx.subscribe_in(&app, window, Self::on_app_event),
            cx.observe_in(&app, window, |this, _, window, cx| {
                this.apply_settings(window, cx);
                cx.notify();
            }),
            cx.subscribe(&map, |this, _, event, cx| {
                if let (MapEvent::Clicked(click, _), Some(operating)) = (event, &this.operating) {
                    operate::click(&operating.operation.session, click, cx);
                }
            }),
            cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    this.zoom_to(f64::from(value.end()), cx);
                }
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                if this.app.read(cx).settings().theme == ThemeChoice::System {
                    theme::apply(ThemeChoice::System, Some(window), cx);
                }
            }),
            // why: a panel that goes away takes the focus with it, and the keys would then reach nothing.
            cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
            // why: a window left behind may not be there to be closed properly.
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active()
                    && let Some(saver) = &this.saver
                {
                    drop(saver.update(cx, Saver::flush));
                }
            }),
        ];
        let mut shell = Self {
            app,
            map,
            art,
            focus,
            welcome,
            saver: None,
            held: None,
            question: None,
            operating: None,
            blocked: None,
            panel_hidden: false,
            shown_problem: None,
            slider,
            zoom_shown: 1.0,
            applied: None,
            loading: Task::ready(()),
            choosing: Task::ready(()),
            saving: Task::ready(()),
            _subscriptions: subscriptions,
        };
        shell.apply_settings(window, cx);
        shell
    }

    /// Keeps the autosave and the saves in `folder`, and reads what is there to resume.
    pub fn keep_saves_in(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.clone();
        let shell = cx.entity();
        let saver = cx.new(|cx| Saver::new(folder, app, &shell, cx));
        self._subscriptions
            .push(cx.observe_in(&saver, window, |this, saver, window, cx| {
                if saver.read(cx).booted()
                    && let Some(opened) = this.held.take()
                {
                    this.show(opened, window, cx);
                }
                cx.notify();
            }));
        self.app.update(cx, |app, cx| app.set_saver(&saver, cx));
        self.saver = Some(saver);
    }

    pub fn map(&self) -> &Entity<MapView> {
        &self.map
    }

    pub fn app(&self) -> &Entity<AppModel> {
        &self.app
    }

    /// Why the last thing asked for could not be done.
    pub fn problem<'a>(&self, cx: &'a App) -> Option<&'a str> {
        self.app.read(cx).problem().map(SharedString::as_ref)
    }

    /// Why what is open cannot be operated.
    pub fn blocked(&self) -> Option<OperateBlocked> {
        self.blocked
    }

    pub(crate) fn track_state<'a>(
        &self,
        app: &'a AppModel,
    ) -> Option<(&'a RailMap, &'a ConnectivityReport)> {
        app.railway
            .as_ref()
            .map(|(file, report)| (file.map.as_ref(), report.as_ref()))
    }

    /// Loads off the main thread and shows what was opened. If it cannot be
    /// loaded, what is open stays and the reason is shown.
    pub fn open(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        let art = self.art.clone();
        let app = self.app.read(cx);
        let held_map = app.railway().map(|file| Arc::clone(&file.map));
        let held_timetable = app.timetable().cloned();
        self.load(window, cx, move || {
            let loaded = railway::load(&source, &art)?;
            let map = loaded
                .railway
                .as_ref()
                .map(|railway| &railway.file.map)
                .or(held_map.as_ref());
            let timetable = loaded.timetable.as_ref().or(held_timetable.as_ref());
            let blocked = blocked_by(map, timetable);
            let file = loaded.railway.as_ref().map(|railway| &railway.file.name);
            let operate = loaded.timetable.is_some()
                && (file.is_some() || matches!(source, Source::Scenario { .. }));
            let name = file
                .or(loaded.timetable.as_ref().map(|file| &file.name))
                .map_or("", String::as_str);
            Ok(Opened {
                ask: asks(name, operate),
                session_lost: false,
                railway: loaded.railway,
                timetable: loaded.timetable,
                blocked,
                snapshot: None,
            })
        });
    }

    /// Takes up a save, resuming its session if it has one.
    fn resume(&mut self, save: OpenedSave, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        let art = self.art.clone();
        self.load(window, cx, move || {
            // why: the player of a named save has been told already, before it was opened.
            let restoring = matches!(ask, Ask::Restoring);
            let file = RailwayFile {
                name: save.documents.name.clone(),
                data: save.documents.railway,
                map: save.map,
                format: save.documents.save_format,
            };
            let timetable = TimetableFile {
                name: save.documents.name,
                timetable: save.documents.timetable,
                format: save.documents.save_format,
            };
            let blocked = blocked_by(Some(&file.map), Some(&timetable));
            let lost = save.stored_session && (save.operate.is_none() || blocked.is_some());
            Ok(Opened {
                ask,
                session_lost: restoring && lost,
                railway: Some(railway::lay_out(file, &art)?),
                timetable: Some(timetable),
                blocked,
                snapshot: save.operate,
            })
        });
    }

    fn resume_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let offer = self
            .saver
            .as_ref()
            .and_then(|saver| saver.read(cx).offer(cx));
        if let Some(offer) = offer {
            self.resume(offer.as_ref().clone(), Ask::Restoring, window, cx);
        }
    }

    /// The work that showing `opened` would lose, or nothing if it is not worth asking about.
    fn at_stake(&self, opened: &Opened, cx: &App) -> Vec<(&'static str, String)> {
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
        if offer.is_none() && session.is_none() {
            return Vec::new();
        }
        let time = session.or_else(|| {
            let snapshot = offer?.operate.as_ref()?;
            started(snapshot.state.time, snapshot.state.run)
        });
        let map: Option<&RailMap> = offer
            .map(|offer| offer.map.as_ref())
            .or_else(|| app.railway().map(|file| file.map.as_ref()));
        let timetable: Option<&Timetable> = offer
            .map(|offer| offer.documents.timetable.as_ref())
            .or_else(|| app.timetable().map(|file| file.timetable.as_ref()));
        replace_dialog::at_stake(
            map.filter(|_| opened.railway.is_some()),
            timetable.filter(|_| opened.timetable.is_some()),
            time,
        )
    }

    fn keep_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.question = None;
        self.app.update(cx, |app, cx| {
            app.set_asking(false, cx);
            // why: a file given at the start may have been turned down, and the way back is from there.
            if app.railway().is_none() && !app.saves_open() {
                app.set_home_open(true, cx);
            }
        });
        self.focus.focus(window, cx);
    }

    fn replace_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, opened)) = self.question.take() {
            self.app.update(cx, |app, cx| app.set_asking(false, cx));
            self.apply(opened, window, cx);
            self.focus.focus(window, cx);
        }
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
    fn show(&mut self, opened: Opened, window: &mut Window, cx: &mut Context<Self>) {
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
            let lost = self.at_stake(&opened, cx);
            if !lost.is_empty() {
                let prompt = replace_dialog::Prompt {
                    title: title.clone(),
                    confirm,
                    lost,
                };
                self.question = Some((prompt, opened));
                self.app.update(cx, |app, cx| app.set_asking(true, cx));
                cx.notify();
                return;
            }
        }
        self.apply(opened, window, cx);
    }

    fn apply(&mut self, opened: Opened, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(saver) = &self.saver {
            saver.update(cx, |saver, cx| match opened.ask {
                Ask::Restoring => saver.take_offer(cx),
                Ask::Replace { .. } => saver.forget_offer(cx),
            });
        }
        let lost = opened.session_lost.then(|| {
            let name = opened.timetable.as_ref().map_or("", |file| &file.name);
            SharedString::from(session_lost_message(name))
        });
        self.end_session(cx);
        if let Some(railway) = opened.railway {
            window.set_window_title(&format!("{} \u{2014} {APP_NAME}", railway.file.name));
            self.map
                .update(cx, |map, cx| map.set_scene(Arc::new(railway.scene), cx));
            self.shown_problem = None;
            self.app.update(cx, |app, _| {
                app.railway = Some((railway.file, Rc::new(railway.report)));
            });
        }
        self.blocked = opened.blocked;
        self.app.update(cx, |app, cx| {
            if let Some(timetable) = opened.timetable {
                app.timetable = Some(timetable);
            }
            app.set_problem(lost, cx);
            app.set_home_open(false, cx);
            app.set_saves_open(false, cx);
        });
        if self.blocked.is_none() {
            self.start_session(opened.snapshot, window, cx);
        }
        cx.notify();
    }

    fn start_session(
        &mut self,
        snapshot: Option<Arc<EngineSnapshot>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        let (Some(railway), Some(timetable)) = (app.railway(), app.timetable()) else {
            return;
        };
        let source = SessionSource {
            map: Arc::clone(&railway.map),
            timetable: Arc::clone(&timetable.timetable),
            snapshot,
        };
        let engines = app.engines.clone();
        let operation = operate::open(
            source,
            operate::new_seed(),
            engines,
            Self::perform,
            window,
            cx,
        );
        let session = operation.session.clone();
        self.app
            .update(cx, |app, _| app.session = Some(session.clone()));
        let (map, app) = (self.map.clone(), self.app.clone());
        macro_rules! panel {
            ($panel:ty) => {
                cx.new(|cx| <$panel>::new(session.clone(), map.clone(), app.clone(), window, cx))
            };
        }
        let panel = panel!(OperatePanel);
        let column = panel!(overlays::Column);
        let layer = panel!(overlays::Layer);
        let dialogs = panel!(Dialogs);
        let observe = cx.observe(&session, |this, session, cx| {
            operate::feed(&session, &this.map, cx);
            cx.notify();
        });
        self.operating = Some(Operating {
            operation,
            panel,
            column,
            layer,
            dialogs,
            _observe: observe,
        });
        // why: the app's observers, the welcome and saves panel among them, learn of the session.
        self.app.update(cx, |_, cx| cx.notify());
    }

    /// Ends the session, if there is one, without waiting for its engine.
    fn end_session(&mut self, cx: &mut Context<Self>) {
        if self.operating.take().is_none() {
            return;
        }
        self.app.update(cx, |app, cx| {
            app.session = None;
            cx.notify();
        });
        self.map.update(cx, |map, cx| {
            map.set_view(None, cx);
            map.set_route_marks(Vec::new(), cx);
        });
    }

    fn perform(&mut self, effect: Effect, window: &mut Window, cx: &mut Context<Self>) {
        match effect {
            Effect::Beep => {
                let app = self.app.read(cx);
                if app.settings().warning_sound {
                    app.sound.beep();
                }
            }
            Effect::SaveLog { file_name, text } => {
                self.saving = operate::save_log(
                    file_name,
                    text,
                    |this, problem, cx| this.set_problem(Some(problem.into()), cx),
                    window,
                    cx,
                );
            }
            Effect::SnapshotReady(id) => {
                self.app
                    .update(cx, |_, cx| cx.emit(AppEvent::SnapshotReady(id)));
            }
        }
    }

    fn on_app_event(
        &mut self,
        _: &Entity<AppModel>,
        event: &AppEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            AppEvent::ChooseFiles => self.choose(window, cx),
            AppEvent::Open(source) => self.open(source.clone(), window, cx),
            AppEvent::Resume(save) => {
                let ask = Ask::Replace {
                    title: format!("Open \u{201c}{}\u{201d}?", save.record.name),
                    confirm: "Replace and open",
                };
                self.resume(save.as_ref().clone(), ask, window, cx);
            }
            AppEvent::ResumeLast => self.resume_last(window, cx),
            AppEvent::CloseHome => {
                // why: closing without a choice resumes, so the autosave is never dropped by a stray Escape.
                let offered = self
                    .saver
                    .as_ref()
                    .is_some_and(|saver| saver.read(cx).boot_offer().is_some());
                if offered {
                    self.resume_last(window, cx);
                } else {
                    self.app.update(cx, |app, cx| app.set_home_open(false, cx));
                    self.focus.focus(window, cx);
                }
            }
            AppEvent::SnapshotReady(_) => {}
        }
    }

    fn set_problem(&mut self, problem: Option<SharedString>, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.set_problem(problem, cx));
    }

    fn choose_files(&mut self, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.choose_files(cx));
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            // why: a railway and its timetable can be picked together.
            multiple: true,
            prompt: None,
        });
        self.choosing = cx.spawn_in(window, async move |this, cx| {
            // why: a cancelled dialog, or a closed one, changes nothing.
            let chosen = match paths.await {
                Ok(Ok(Some(paths))) => Ok(paths),
                Ok(Err(error)) => Err(error.to_string()),
                Ok(Ok(None)) | Err(_) => Ok(Vec::new()),
            };
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(mut paths) => match paths.len() {
                    0 => {}
                    1 => {
                        if let Some(path) = paths.pop() {
                            this.open(Source::File(path), window, cx);
                        }
                    }
                    _ => this.open(Source::Files(paths), window, cx),
                },
                Err(error) => this.set_problem(Some(error.into()), cx),
            });
        });
    }

    fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = *self.app.read(cx).settings();
        let before = self.applied.replace(settings);
        if before == Some(settings) {
            return;
        }
        // why: following the system is the start, which whoever opened the window has set already.
        if before.map_or(ThemeChoice::System, |before| before.theme) != settings.theme {
            theme::apply(settings.theme, Some(window), cx);
        }
        self.map.update(cx, |map, cx| {
            map.show_long_refs(settings.show_long_service_refs, cx);
            map.set_signals_on_right(settings.signals_on_right, cx);
        });
        menus::set(&settings, cx);
    }

    fn shortcut_state(&self, cx: &App) -> ShortcutState {
        let app = self.app.read(cx);
        let session = app.session().map(|session| session.read(cx));
        ShortcutState {
            session_open: session.is_some(),
            can_call_on: session
                .and_then(|session| session.view.as_ref())
                .is_some_and(|view| view.trains.iter().any(|train| train.calling_on_allowed)),
            operate_dialog_open: session.is_some_and(|session| session.operate_dialog_open()),
            documents_locked: app.home_open() || app.saves_open() || app.asking(),
            shortcuts_open: app.shortcuts_open(),
        }
    }

    /// Does what a key, a menu item or a button asked, unless it is not to be had just now.
    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        // why: a question about losing work waits for its answer, and nothing may open behind it.
        let answers = matches!(
            command,
            Command::Key(ShortcutId::Escape)
                | Command::CloseWindow
                | Command::Minimize
                | Command::ZoomWindow
        );
        if (self.question.is_some() && !answers) || !command.is_live(&self.shortcut_state(cx)) {
            return;
        }
        match command {
            Command::Key(id) => self.run_key(id, window, cx),
            Command::Toggle(toggle) => self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.flip(toggle), cx);
            }),
            Command::Theme(choice) => self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.theme = choice, cx);
            }),
            Command::Scenario(at) => {
                if let Some(scenario) = SCENARIOS.get(at) {
                    let source = Source::Scenario {
                        scenario,
                        timetable: scenario.default_timetable,
                    };
                    self.open(source, window, cx);
                }
            }
            Command::Home => self.app.update(cx, |app, cx| app.show_home(cx)),
            Command::Restart => self.act(cx, |session| session.restart()),
            Command::SaveLog => self.act(cx, |session| {
                session.save_performance_log(FileTime::now());
            }),
            Command::Summary => self.act(cx, |session| session.toggle_summary()),
            Command::Pan(pan) => self.pan(pan, PAN_KEY_STEP, cx),
            Command::CloseWindow => window.remove_window(),
            Command::Minimize => window.minimize_window(),
            Command::ZoomWindow => window.zoom_window(),
        }
    }

    fn run_key(&mut self, id: ShortcutId, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            ShortcutId::ToggleTrackInfo
            | ShortcutId::ToggleTrainInfo
            | ShortcutId::ToggleTrainTimetable => {
                // why: bound as the switches, which is how they come here.
                if let Some(toggle) = crate::settings::Toggle::ALL
                    .into_iter()
                    .find(|&toggle| Command::Toggle(toggle).shortcut() == Some(id))
                {
                    self.run(Command::Toggle(toggle), window, cx);
                }
            }
            ShortcutId::OperateRunPause => self.act(cx, |session| session.run_or_pause()),
            ShortcutId::OperateSlower => {
                self.act(cx, |session| session.change_speed(SpeedStep::Slower));
            }
            ShortcutId::OperateFaster => {
                self.act(cx, |session| session.change_speed(SpeedStep::Faster));
            }
            ShortcutId::RouteAuto => {
                self.act(cx, |session| session.choose_route_kind(RouteKind::Auto));
            }
            ShortcutId::RouteAutoAll => self.act(cx, |session| session.set_all_auto_routes()),
            ShortcutId::RoutePreferred => {
                self.act(cx, |session| {
                    session.choose_route_kind(RouteKind::Preferred)
                });
            }
            ShortcutId::RouteUnrestricted => {
                self.act(cx, |session| {
                    session.choose_route_kind(RouteKind::Unrestricted);
                });
            }
            ShortcutId::RouteCallOn => self.act(cx, |session| session.toggle_call_on()),
            ShortcutId::RouteCancel => self.act(cx, |session| session.toggle_route_cancel()),
            ShortcutId::OperateLog => self.act(cx, |session| session.toggle_log()),
            ShortcutId::OperateActionsDue => {
                self.act(cx, |session| session.toggle_actions_due());
            }
            ShortcutId::ZoomIn => self.map.update(cx, MapView::zoom_in),
            ShortcutId::ZoomOut => self.map.update(cx, MapView::zoom_out),
            ShortcutId::FitToView => self.map.update(cx, MapView::fit_to_view),
            ShortcutId::GoHome => self.map.update(cx, MapView::go_home),
            ShortcutId::Save => self.app.update(cx, |app, cx| app.set_saves_open(true, cx)),
            ShortcutId::Load => self.choose_files(cx),
            ShortcutId::Help => self.app.update(cx, |app, cx| {
                app.set_shortcuts_open(!app.shortcuts_open(), cx);
            }),
            ShortcutId::Escape => self.escape(window, cx),
            // why: the map draws no grid, so the key is neither bound nor listed.
            ShortcutId::ToggleGrid => {}
        }
    }

    fn act(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut rail_session::session::Session),
    ) {
        if let Some(operating) = &self.operating {
            operating.operation.session.update(cx, |session, cx| {
                act(session);
                cx.notify();
            });
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.question.is_some() {
            self.keep_work(window, cx);
            return;
        }
        let app = self.app.read(cx);
        if app.shortcuts_open() {
            self.close_shortcuts(cx);
            return;
        }
        if app.saves_open() || app.home_open() {
            self.welcome
                .update(cx, |welcome, cx| welcome.escape(window, cx));
            return;
        }
        let Some(session) = app.session().map(|session| session.read(cx)) else {
            return;
        };
        let action = resolve_escape(&EscapeContext {
            shortcuts_open: false,
            operate_dialog_open: session.operate_dialog_open(),
            train_menu_open: session.train_menu.is_some(),
            route_start: session.route_start.is_some(),
            cancel_armed: session.cancel_armed,
        });
        match action {
            EscapeAction::None => {}
            EscapeAction::CloseTrainMenu => self.act(cx, |session| session.close_train_menu()),
            EscapeAction::AbandonRoute => self.act(cx, |session| session.abandon_route()),
            EscapeAction::DisarmRouteCancel => {
                self.act(cx, |session| session.disarm_route_cancel());
            }
        }
    }

    fn close_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.app
            .update(cx, |app, cx| app.set_shortcuts_open(false, cx));
    }

    /// Moves the map so that more of what lies that way comes into view.
    fn pan(&mut self, pan: Pan, step: f64, cx: &mut Context<Self>) {
        let delta = match pan {
            Pan::Up => vec2(0.0, step),
            Pan::Down => vec2(0.0, -step),
            Pan::Left => vec2(step, 0.0),
            Pan::Right => vec2(-step, 0.0),
        };
        self.map.update(cx, |map, cx| {
            let mut camera = map.camera();
            camera.pan_by(delta);
            map.set_camera(camera, cx);
        });
    }

    fn zoom_to(&mut self, zoom: f64, cx: &mut Context<Self>) {
        self.map.update(cx, |map, cx| {
            let bounds = map.bounds();
            let centre = vec2(
                f64::from(f32::from(bounds.size.width)) / 2.0,
                f64::from(f32::from(bounds.size.height)) / 2.0,
            );
            let mut camera = map.camera();
            camera.zoom_to(zoom, centre);
            map.set_camera(camera, cx);
        });
        self.zoom_shown = self.map.read(cx).camera().zoom();
        cx.notify();
    }

    fn show_zoom(&mut self, zoom: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_shown = zoom;
        self.slider
            .update(cx, |slider, cx| slider.set_value(zoom as f32, window, cx));
        cx.notify();
    }

    pub(crate) fn show_problem(&mut self, at: Cell, cx: &mut Context<Self>) {
        self.shown_problem = Some(at);
        self.map
            .update(cx, |map, cx| map.show_cell_close_up(at, cx));
        cx.notify();
    }

    /// What is wrong or missing, one card to each.
    fn notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let app = self.app.read(cx);
        let problem = app.problem().cloned();
        let failure = app.session().and_then(|session| {
            let session = session.read(cx);
            (session.status == SessionStatus::Error).then(|| session.error.clone())
        });
        let nothing_open = app.railway().is_none() && app.timetable().is_none();
        let need = match self.blocked {
            _ if app.session().is_some() => None,
            _ if nothing_open => Some((
                "Open a railway and a timetable to operate.".to_owned(),
                "Open\u{2026}",
            )),
            Some(blocked @ OperateBlocked::NoRailway) => {
                Some((blocked.notice(), "Open railway\u{2026}"))
            }
            Some(blocked) => Some((blocked.notice(), "Open timetable\u{2026}")),
            None => None,
        };

        let mut notices = Vec::new();
        if let Some(problem) = problem {
            notices.push(
                div()
                    .id("load-problem-text")
                    .aria_label(problem.clone())
                    .occlude()
                    .w_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .child(
                        Alert::error("load-problem", problem.to_string()).on_close(cx.listener(
                            |this, _, window, cx| {
                                this.set_problem(None, cx);
                                this.focus.focus(window, cx);
                            },
                        )),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        if let Some(failure) = failure {
            let message = failure.unwrap_or_default();
            notices.push(
                div()
                    .id("session-error")
                    .aria_label(message.clone())
                    .occlude()
                    .w_full()
                    .rounded_lg()
                    .bg(cx.theme().background)
                    .child(
                        Alert::error("session-error-alert", message)
                            .title("The simulation stopped"),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        if let Some((text, action)) = need {
            notices.push(
                div()
                    .id("needed")
                    .aria_label(text.clone())
                    .occlude()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .shadow_sm()
                    .text_xs()
                    .child(div().flex_1().child(text))
                    .child(
                        Button::new("open-needed")
                            .outline()
                            .xsmall()
                            .label(action)
                            .on_click(cx.listener(|this, _, _, cx| this.choose_files(cx))),
                    )
                    .test_support()
                    .into_any_element(),
            );
        }
        notices
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = side_panel::is_narrow(window);
        let notices = self.notices(cx);
        let operating = self.operating.as_ref();
        let column = operating.map(|operating| operating.column.clone());
        let layer = operating.map(|operating| operating.layer.clone());
        let dialogs = operating.map(|operating| operating.dialogs.clone());
        let panel = operating.map(|operating| operating.panel.clone());
        let panel = panel.map(|panel| {
            let toggle = cx.listener(|this: &mut Self, _: &ClickEvent, _, cx| {
                this.panel_hidden = !this.panel_hidden;
                cx.notify();
            });
            side_panel::side_panel(panel.into(), narrow, self.panel_hidden, toggle, cx)
        });
        let shortcuts = self
            .app
            .read(cx)
            .shortcuts_open()
            .then(|| shortcuts_dialog::shortcuts_dialog(cx));
        let map = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(self.map.clone())
            .child(
                div()
                    .absolute()
                    .top_16()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .px_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .max_w(px(448.))
                            .children(notices)
                            .children(column),
                    ),
            )
            .children(layer.map(|layer| div().absolute().inset_0().child(layer)))
            .child(toolbar::open_bar(cx))
            .child(toolbar::pan_pad(cx))
            .child(toolbar::zoom_bar(self, cx));
        let question = self
            .question
            .as_ref()
            .map(|(prompt, _)| replace_dialog::replace_dialog(prompt, cx));
        let status = status_bar::status_bar(self, self.shown_problem, self.focus.clone(), cx);
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .key_context(commands::CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, run: &Run, window, cx| this.run(run.0, window, cx)))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(map)
                    .children(panel),
            )
            .child(status)
            .children(dialogs)
            .child(self.welcome.clone())
            .children(question)
            .children(shortcuts)
    }
}
