//! The window: the map and what is around it, the open documents, the mode and the session.

mod files;
mod flow;
mod image;
mod keys;
mod mode_switcher;
mod model;
mod notices;
mod open;
mod railos;
mod replace_dialog;
mod shortcuts_dialog;
mod timetable;
mod toolbar;
mod tutorial;

use std::{path::PathBuf, sync::Arc};

use rail_core::timetable::Timetable;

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
    timetable::{Cell, MoveDirection, SimTime},
};
use rail_editor::{
    Editor,
    timetable::TimetableEditor,
    tools::{Tool, direction::DirectionMode},
};
use rail_session::{
    documents::{OperateBlocked, SCENARIOS},
    file_stamp::FileTime,
    messages::SessionSource,
    operate_input::ClickButton,
    saves::AppMode,
    session::{Effect, SessionStatus},
    shortcuts::{
        EscapeAction, EscapeContext, ShortcutId, ShortcutState, TimetableKeys, resolve_escape,
    },
};
use rail_sim::{
    clock::SpeedStep,
    snapshot::EngineSnapshot,
    types::{RouteKind, RunState},
};

pub use files::TimetableExport;
pub(crate) use model::is_empty_timetable;
pub use model::{
    AppEvent, AppModel, NEW_RAILWAY_NAME, Operated, RailwayDocument, TimetableDocument,
};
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
        self,
        builder::Builder,
        dialogs::Dialogs,
        operate_panel::OperatePanel,
        overlays,
        railos_dialog::RailosDialogModel,
        timetable::panel::{SaveAnalysis, TimetablePanel},
        welcome::Welcome,
    },
    railos_import::ImportNotice,
    railway::Source,
    saving::Saver,
    scene::MapScene,
    settings::{Settings, ThemeChoice},
    side_panel, status_bar, theme,
    tutorial::TutorialController,
    updates::{self, UpdateCheck},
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
    /// The timetable editor's panel, while that is the mode.
    timetable_panel: Option<(Entity<TimetablePanel>, Subscription)>,
    /// What tells of the track under the pointer in timetable mode.
    track_tip: Entity<overlays::TrackTip>,
    /// The mode that was asked for and refused, and the screen says why.
    blocked_notice: Option<AppMode>,
    /// What [`Shell::gate`] last found, and what it found it from.
    gate: Option<(u64, Arc<Timetable>, Option<OperateBlocked>)>,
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
    railos: RailosDialogModel,
    import_notice: Option<ImportNotice>,
    railos_task: Task<()>,
    tutorial: TutorialController,
    update_notice: Option<UpdateCheck>,
    update_task: Task<()>,
    _subscriptions: Vec<Subscription>,
}

fn started(time: SimTime, run: RunState) -> Option<SimTime> {
    (run != RunState::Prestart).then_some(time)
}

/// The window's title for a railway.
fn title(name: &str) -> String {
    format!("{name} \u{2014} {APP_NAME}")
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
        let track_tip = cx.new(|cx| overlays::TrackTip::new(map.clone(), app.clone(), cx));
        let timetable = app.read(cx).timetable().clone();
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
            cx.observe(&timetable, |this, _, cx| this.timetable_changed(cx)),
            cx.subscribe(&map, |this, _, event, cx| {
                let MapEvent::Clicked(click, _) = event else {
                    return;
                };
                if let Some(operating) = &this.operating {
                    operate::click(&operating.operation.session, click, cx);
                } else if click.button == ClickButton::Left && this.picking(cx) {
                    this.edit_timetable(cx, |timetable, map| {
                        timetable.complete_cell_pick(click.cell, map);
                    });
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
            timetable_panel: None,
            track_tip,
            blocked_notice: None,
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
            railos: RailosDialogModel::default(),
            import_notice: None,
            railos_task: Task::ready(()),
            tutorial: TutorialController::new(),
            update_notice: None,
            update_task: Task::ready(()),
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
        flow::blocked_by(app.editor().read(cx), app.timetable().read(cx).timetable())
    }

    /// [`Shell::blocked`], worked out again only when the documents change.
    fn gate(&mut self, cx: &App) -> Option<OperateBlocked> {
        let app = self.app.read(cx);
        let revision = app.editor().read(cx).revision();
        let timetable = app.timetable().read(cx).timetable();
        match &self.gate {
            Some((at, of, blocked)) if *at == revision && Arc::ptr_eq(of, timetable) => *blocked,
            _ => {
                let timetable = Arc::clone(timetable);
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
        self.tutorial.on_editor_change(self.editor(cx).read(cx));
        self.drop_answered_notice(cx);
        cx.notify();
    }

    fn start_session(
        &mut self,
        snapshot: Option<Arc<EngineSnapshot>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        let map = Arc::clone(app.editor().read(cx).map());
        let source = SessionSource {
            map: Arc::clone(&map),
            timetable: Arc::clone(app.timetable().read(cx).timetable()),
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
            this.tutorial.on_session_view(session.read(cx).view.clone());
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
            AppEvent::NewTimetable => self.new_timetable(window, cx),
            AppEvent::NewTimetableOn(paths) => self.new_timetable_on(paths.clone(), window, cx),
            AppEvent::SaveRailway { choose } => self.save_railway(*choose, window, cx),
            AppEvent::StartTutorial(lesson) => self.start_tutorial(*lesson, window, cx),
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
            multiple: self.app.read(cx).mode() != AppMode::Timetable,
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
                Ok(paths) if paths.is_empty() => {}
                Ok(paths) => this.open_picked(paths, window, cx),
                Err(error) => this.set_problem(Some(error.into()), cx),
            });
        });
    }

    fn set_menus(&self, cx: &mut Context<Self>) {
        let settings = *self.app.read(cx).settings();
        menus::set(
            &menus::MenuState {
                mode: self.app.read(cx).mode(),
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

    pub(crate) fn show_problem(&mut self, at: Cell, cx: &mut Context<Self>) {
        self.shown_problem = Some(at);
        self.map
            .update(cx, |map, cx| map.show_cell_close_up(at, cx));
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = side_panel::is_narrow(window);
        let notices = self.notices(window, cx);
        let mode = self.app.read(cx).mode();
        let locked = mode_switcher::Locked {
            timetable: self.refusal(AppMode::Timetable, cx),
            operate: (mode != AppMode::Operate).then(|| self.gate(cx)).flatten(),
        };
        let picking = self.picking(cx);
        let operating = self.operating.as_ref();
        let column = operating.map(|operating| operating.column.clone());
        let layer = operating.map(|operating| operating.layer.clone());
        let dialogs = operating.map(|operating| operating.dialogs.clone());
        let panel = operating
            .map(|operating| {
                (
                    side_panel::Panel::Operate,
                    AnyView::from(operating.panel.clone()),
                )
            })
            .or_else(|| {
                let (panel, _) = self.timetable_panel.as_ref()?;
                Some((side_panel::Panel::Timetable, panel.clone().into()))
            });
        let panel = panel.map(|(which, content)| {
            // why: a pick on the map needs the map, so the panel over it stands aside.
            let shown = !(narrow && (self.panel_hidden || picking));
            let toggle = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.panel_hidden = shown;
                // why: a pick is what holds the panel back, so asking for the panel gives it up.
                if this.picking(cx) {
                    this.edit_timetable(cx, |timetable, _| timetable.cancel_cell_pick());
                }
                cx.notify();
            });
            side_panel::side_panel(which, content, narrow, shown, toggle, cx)
        });
        let shortcuts = self
            .app
            .read(cx)
            .shortcuts_open()
            .then(|| shortcuts_dialog::shortcuts_dialog(cx));
        let switcher = mode_switcher::mode_switcher(mode, locked, cx).into_any_element();
        let notices = div()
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
            )
            .into_any_element();
        // why: in a narrow window the panel lies over the map, and must not hide these.
        let (under, over) = if narrow {
            (None, Some([switcher, notices]))
        } else {
            (Some([switcher, notices]), None)
        };
        let map = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(self.map.clone())
            .children(under.into_iter().flatten())
            .children(layer.map(|layer| div().absolute().inset_0().child(layer)))
            .children(
                (mode == AppMode::Timetable)
                    .then(|| div().absolute().inset_0().child(self.track_tip.clone())),
            )
            .child(toolbar::open_bar(mode, cx))
            .child(toolbar::pan_pad(cx))
            .child(toolbar::zoom_bar(self, cx))
            .children(
                (mode == AppMode::Railway)
                    .then(|| div().absolute().inset_0().child(self.builder.clone())),
            )
            .children(self.render_tutorial_card(mode, window, cx));
        let question = self
            .question
            .as_ref()
            .map(|question| replace_dialog::question_dialog(question, cx));
        let railos_overlay = self.railos.open.then(|| self.render_railos_dialog(cx));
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
                    .children(panel)
                    .children(over.into_iter().flatten()),
            )
            .child(status)
            .children(dialogs)
            .child(self.welcome.clone())
            .children(railos_overlay)
            .children(question)
            .children(shortcuts)
    }
}
