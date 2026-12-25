//! The window: the map and what is around it, the open documents, the mode and the session.

mod flow;
mod image;
mod mode_switcher;
mod model;
mod replace_dialog;
mod shortcuts_dialog;
mod toolbar;

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _, WindowExt as _,
        alert::Alert,
        button::{Button, ButtonVariants as _},
        input,
        slider::{SliderEvent, SliderState},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::{RailMap, connectivity::ConnectivityReport},
    timetable::{Cell, SimTime},
};
use rail_editor::{
    Editor,
    tools::{Tool, direction::DirectionMode},
};
use rail_session::{
    documents::{OperateBlocked, SCENARIOS},
    file_stamp::FileTime,
    messages::SessionSource,
    saves::AppMode,
    session::{Effect, SessionStatus},
    shortcuts::{EscapeAction, EscapeContext, ShortcutId, ShortcutState, resolve_escape},
};
use rail_sim::{
    clock::SpeedStep,
    snapshot::EngineSnapshot,
    types::{RouteKind, RunState},
};

pub use model::{AppEvent, AppModel, NEW_RAILWAY_NAME, Operated, RailwayDocument};
pub use toolbar::PAN_BUTTON_STEP;

use self::flow::{Opened, Question};
use crate::{
    art::ArtLibrary,
    camera::{MAX_ZOOM, MIN_ZOOM, vec2},
    commands::{self, Command, Pan, Run},
    fonts,
    map_view::{MapEvent, MapView},
    menus,
    operate::{self, Operation},
    panels::{
        builder::Builder, dialogs::Dialogs, operate_panel::OperatePanel, overlays, welcome::Welcome,
    },
    railway::Source,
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
    art: Arc<ArtLibrary>,
    map: Entity<MapView>,
    focus: FocusHandle,
    welcome: Entity<Welcome>,
    builder: Entity<Builder>,
    saver: Option<Entity<Saver>>,
    /// What waits for the autosave to have been read before it is shown.
    held: Option<Opened>,
    /// What waits for the player to agree to lose their work.
    question: Option<Question>,
    operating: Option<Operating>,
    /// Operating was asked for and refused, and the screen says why.
    blocked_notice: bool,
    /// What [`Shell::gate`] last found, and what it found it from.
    gate: Option<(u64, usize, Option<OperateBlocked>)>,
    /// The steps the menu bar was last told undo and redo would take.
    menu_steps: (Option<String>, Option<String>),
    /// Goes up whenever other documents are opened.
    opened: u64,
    panel_hidden: bool,
    shown_problem: Option<Cell>,
    slider: Entity<SliderState>,
    zoom_shown: f64,
    /// The settings the map, the editor and the menu bar were last told of.
    applied: Option<Settings>,
    /// why: a newer open replaces the task, which drops the older one.
    loading: Task<()>,
    choosing: Task<()>,
    saving: Task<()>,
    /// Ends when the railway files asked for have been written.
    writing: Task<()>,
    /// The picture being made, if one is.
    imaging: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn started(time: SimTime, run: RunState) -> Option<SimTime> {
    (run != RunState::Prestart).then_some(time)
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
        let app = cx.new(AppModel::new);
        let editor = app.read(cx).editor().clone();
        // why: a picture handed in stands until the railway first changes.
        let picture = (!scene.cells.is_empty() || !scene.labels.is_empty()).then(|| scene.clone());
        let map = cx.new({
            let art = art.clone();
            |_| MapView::new(scene, art)
        });
        map.update(cx, |map, cx| {
            map.edit(editor.clone(), cx);
            if let Some(picture) = picture {
                map.set_scene(picture, cx);
            }
        });
        let welcome = cx.new(|cx| Welcome::new(app.clone(), window, cx));
        let builder = cx.new(|cx| Builder::new(app.clone(), map.clone(), window, cx));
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
            cx.observe(&editor, |this, _, cx| this.editor_changed(cx)),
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
            art,
            map,
            focus,
            welcome,
            builder,
            saver: None,
            held: None,
            question: None,
            operating: None,
            blocked_notice: false,
            gate: None,
            menu_steps: (None, None),
            opened: 0,
            panel_hidden: false,
            shown_problem: None,
            slider,
            zoom_shown: 1.0,
            applied: None,
            loading: Task::ready(()),
            choosing: Task::ready(()),
            saving: Task::ready(()),
            writing: Task::ready(()),
            imaging: None,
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

    /// Whether a map image is currently being composed or saved.
    pub fn is_imaging(&self) -> bool {
        self.imaging.is_some()
    }

    /// Why the last thing asked for could not be done.
    pub fn problem<'a>(&self, cx: &'a App) -> Option<&'a str> {
        self.app.read(cx).problem().map(SharedString::as_ref)
    }

    /// Why what is open cannot be operated.
    pub fn blocked(&self, cx: &App) -> Option<OperateBlocked> {
        let app = self.app.read(cx);
        flow::blocked_by(app.editor().read(cx), app.timetable())
    }

    /// [`Shell::blocked`], worked out again only when the documents change.
    fn gate(&mut self, cx: &App) -> Option<OperateBlocked> {
        let app = self.app.read(cx);
        let revision = app.editor().read(cx).revision();
        let timetable = app
            .timetable()
            .map_or(0, |file| Arc::as_ptr(&file.timetable).addr());
        match self.gate {
            Some((at, of, blocked)) if (at, of) == (revision, timetable) => blocked,
            _ => {
                let blocked = self.blocked(cx);
                self.gate = Some((revision, timetable, blocked));
                blocked
            }
        }
    }

    pub(crate) fn track_state<'a>(&self, cx: &'a App) -> (&'a RailMap, &'a ConnectivityReport) {
        let editor = self.app.read(cx).editor().read(cx);
        (editor.map(), editor.report())
    }

    fn editor(&self, cx: &App) -> Entity<Editor> {
        self.app.read(cx).editor().clone()
    }

    /// Changes the editor and tells whoever shows it.
    fn edit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Editor)) {
        self.editor(cx).update(cx, |editor, cx| {
            edit(editor);
            cx.notify();
        });
    }

    fn editor_changed(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor(cx);
        let editor = editor.read(cx);
        let steps = (editor.history().undo_label(), editor.history().redo_label());
        if steps != (self.menu_steps.0.as_deref(), self.menu_steps.1.as_deref()) {
            self.menu_steps = (steps.0.map(str::to_owned), steps.1.map(str::to_owned));
            self.set_menus(cx);
        }
        // why: an edit error (such as an invalid picture) belongs in the window's problem banner.
        if let Some(problem) = self
            .editor(cx)
            .update(cx, |editor, _| editor.problem.take())
        {
            self.set_problem(Some(problem.into()), cx);
        }
        // why: the toolbar switches the arrows on the editor, and the switch is remembered too.
        let shown = self.editor(cx).read(cx).show_directions;
        if self
            .applied
            .is_some_and(|applied| applied.show_directions != shown)
        {
            self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.show_directions = shown, cx);
            });
        }
        if self.blocked_notice && self.gate(cx).is_none() {
            self.blocked_notice = false;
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
        let Some(timetable) = app.timetable() else {
            return;
        };
        let map = Arc::clone(app.editor().read(cx).map());
        let source = SessionSource {
            map: Arc::clone(&map),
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
        self.app.update(cx, |app, _| {
            app.session = Some(session.clone());
            app.operated = Some(Operated { map });
        });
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
        self.set_menus(cx);
        // why: the app's observers, the welcome and saves panel among them, learn of the session.
        self.app.update(cx, |_, cx| cx.notify());
    }

    /// Ends the session, if there is one, without waiting for its engine.
    fn end_session(&mut self, cx: &mut Context<Self>) {
        if self.operating.take().is_none() {
            return;
        }
        self.set_menus(cx);
        self.app.update(cx, |app, cx| {
            app.session = None;
            app.operated = None;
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
            AppEvent::Resume(save) => self.resume_named(save.as_ref().clone(), window, cx),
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
            AppEvent::SetMode(mode) => self.request_mode(*mode, window, cx),
            AppEvent::NewRailway => self.new_railway(window, cx),
            AppEvent::SaveRailway { choose } => self.save_railway(*choose, window, cx),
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

    fn set_menus(&self, cx: &mut Context<Self>) {
        let settings = *self.app.read(cx).settings();
        menus::set(
            &menus::MenuState {
                settings,
                undo: self.menu_steps.0.as_deref(),
                redo: self.menu_steps.1.as_deref(),
                operating: self.operating.is_some(),
            },
            cx,
        );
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
            map.set_grid(settings.show_grid, cx);
            map.set_heatmap_red_high(settings.heatmap_red_high, cx);
        });
        if self.editor(cx).read(cx).show_directions != settings.show_directions {
            self.edit(cx, |editor| {
                editor.show_directions = settings.show_directions;
            });
        }
        self.set_menus(cx);
    }

    fn shortcut_state(&self, cx: &App) -> ShortcutState {
        let app = self.app.read(cx);
        let session = app.session().map(|session| session.read(cx));
        let editor = app.editor().read(cx);
        ShortcutState {
            mode: app.mode(),
            session_open: session.is_some(),
            can_call_on: session
                .and_then(|session| session.view.as_ref())
                .is_some_and(|view| view.trains.iter().any(|train| train.calling_on_allowed)),
            operate_dialog_open: session.is_some_and(|session| session.operate_dialog_open()),
            documents_locked: app.home_open() || app.saves_open() || app.asking(),
            shortcuts_open: app.shortcuts_open(),
            direction_tool: editor.tool() == Tool::Direction,
            element_selected: editor.selected_element.is_some(),
            area_selected: editor.selected_area.is_some(),
            piece_held: editor.held.is_some(),
            can_undo: editor.history().undo_label().is_some(),
            can_redo: editor.history().redo_label().is_some(),
            railway_connected: editor.report().connected,
            edit_dialog_open: editor.label.pending.is_some() || editor.label.pending_name.is_some(),
        }
    }

    /// why: a menu can be clicked while a field has the focus, which then keeps its own editing.
    fn leave_to_field(command: Command, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let action: Box<dyn Action> = match command {
            Command::Key(ShortcutId::Undo) => Box::new(input::Undo),
            Command::Key(ShortcutId::Redo) => Box::new(input::Redo),
            Command::Key(ShortcutId::Cut) => Box::new(input::Cut),
            Command::Key(ShortcutId::Copy) => Box::new(input::Copy),
            Command::Key(ShortcutId::Paste) => Box::new(input::Paste),
            Command::Key(ShortcutId::DeleteElement) => Box::new(input::Delete),
            _ => return false,
        };
        if window.focused_input(cx).is_none() {
            return false;
        }
        window.dispatch_action(action, cx);
        true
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
        if Self::leave_to_field(command, window, cx)
            || (self.question.is_some() && !answers)
            || !command.is_live(&self.shortcut_state(cx))
        {
            return;
        }
        match command {
            Command::Key(id) => self.run_key(id, window, cx),
            Command::Tool(tool) => self.edit(cx, |editor| editor.set_tool(tool)),
            Command::Toggle(toggle) => self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.flip(toggle), cx);
            }),
            Command::Theme(choice) => self.app.update(cx, |app, cx| {
                app.change_settings(|settings| settings.theme = choice, cx);
            }),
            Command::NewRailway => self.new_railway(window, cx),
            Command::SaveRailwayAs => self.save_railway(true, window, cx),
            Command::SaveImage(kind) => self.save_image(kind, window, cx),
            Command::Saves => self.app.update(cx, |app, cx| app.set_saves_open(true, cx)),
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
            | ShortcutId::ToggleTrainTimetable
            | ShortcutId::ToggleGrid
            | ShortcutId::ToggleDirections => {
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
            ShortcutId::ToolSelect => self.edit(cx, |editor| editor.set_tool(Tool::Select)),
            ShortcutId::ToolAdd => self.edit(cx, |editor| editor.set_tool(Tool::Add)),
            ShortcutId::ToolText => self.edit(cx, |editor| editor.set_tool(Tool::Text)),
            ShortcutId::ToolLink => self.edit(cx, |editor| editor.set_tool(Tool::Link)),
            ShortcutId::ToolSection => self.edit(cx, |editor| editor.set_tool(Tool::Section)),
            ShortcutId::ToolDirection => self.edit(cx, |editor| editor.set_tool(Tool::Direction)),
            ShortcutId::ToggleEraseMode => self.edit(cx, |editor| {
                editor.direction.mode = match editor.direction.mode {
                    DirectionMode::Set => DirectionMode::Erase,
                    DirectionMode::Erase => DirectionMode::Set,
                };
            }),
            ShortcutId::ToggleLinkHighlights => self.edit(cx, |editor| {
                editor.show_link_highlights = !editor.show_link_highlights;
            }),
            ShortcutId::ModeRailway => self.request_mode(AppMode::Railway, window, cx),
            ShortcutId::ModeOperate => self.request_mode(AppMode::Operate, window, cx),
            ShortcutId::SetHome => {
                if let Some(home) = self.map.read(cx).visible_home() {
                    self.edit(cx, |editor| editor.set_home(home));
                }
            }
            ShortcutId::Undo => self.edit(cx, Editor::undo),
            ShortcutId::Redo => self.edit(cx, Editor::redo),
            ShortcutId::Cut => self.app.update(cx, AppModel::cut),
            ShortcutId::Copy => self.app.update(cx, AppModel::copy),
            ShortcutId::Paste => self.app.update(cx, AppModel::paste),
            ShortcutId::DeleteElement | ShortcutId::DeleteElementBackspace => {
                self.edit(cx, Editor::delete_selection);
            }
            ShortcutId::Save if self.app.read(cx).mode() == AppMode::Operate => {
                self.app.update(cx, |app, cx| app.set_saves_open(true, cx));
            }
            ShortcutId::Save => self.save_railway(false, window, cx),
            ShortcutId::Load => self.choose_files(cx),
            ShortcutId::Help => self.app.update(cx, |app, cx| {
                app.set_shortcuts_open(!app.shortcuts_open(), cx);
            }),
            ShortcutId::Escape => self.escape(window, cx),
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
        if app.mode() == AppMode::Railway {
            self.edit(cx, |editor| {
                editor.escape();
            });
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
    fn notices(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let refused = if self.blocked_notice {
            self.gate(cx)
        } else {
            None
        };
        let app = self.app.read(cx);
        let problem = app.problem().cloned();
        let failure = app.session().and_then(|session| {
            let session = session.read(cx);
            (session.status == SessionStatus::Error).then(|| session.error.clone())
        });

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
        if let Some(blocked) = refused {
            let text = blocked.notice();
            let open = match blocked {
                OperateBlocked::NoRailway => Some("Open railway\u{2026}"),
                // why: it is the railway that needs work, which is on the screen.
                OperateBlocked::Unfinished => None,
                OperateBlocked::NoTimetable
                | OperateBlocked::TooManyRuns(_)
                | OperateBlocked::TimetableErrors => Some("Open timetable\u{2026}"),
            };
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
                    .children(open.map(|label| {
                        Button::new("open-needed")
                            .outline()
                            .xsmall()
                            .label(label)
                            .on_click(cx.listener(|this, _, _, cx| this.choose_files(cx)))
                    }))
                    .child(
                        Button::new("dismiss-needed")
                            .link()
                            .xsmall()
                            .label("Dismiss")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.blocked_notice = false;
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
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
        let mode = self.app.read(cx).mode();
        let blocked = (mode == AppMode::Railway).then(|| self.gate(cx)).flatten();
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
            .child(mode_switcher::mode_switcher(mode, blocked, cx))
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
            .child(toolbar::open_bar(mode, cx))
            .child(toolbar::pan_pad(cx))
            .child(toolbar::zoom_bar(self, cx))
            .children(
                (mode == AppMode::Railway)
                    .then(|| div().absolute().inset_0().child(self.builder.clone())),
            );
        let question = self
            .question
            .as_ref()
            .map(|question| replace_dialog::question_dialog(question, cx));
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
