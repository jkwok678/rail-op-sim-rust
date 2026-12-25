//! The window operating a railway: opening, the session, its keys and its end.

#![cfg(test)]

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui_kit::{
    AppContext as _, Entity, KeyContext, Keystroke, Modifiers, TestAppContext, VisualTestContext,
    base, point, px, test::TestWindowExt as _,
};
use rail_app::{
    art::ArtLibrary,
    commands::{Command, Run},
    map_view::MapView,
    menus::MenuState,
    operate::{Reply, Sound},
    railway::Source,
    settings::{Settings, ThemeChoice, Toggle},
    shell::{self, Shell},
};
use rail_core::track::TrackKind;
use rail_session::{
    documents::{OperateBlocked, SCENARIOS},
    engine_thread::EngineLink,
    messages::{FromEngine, ToEngine},
    saves::AppMode,
    session::{Session, SessionStatus},
    shortcuts::ShortcutId,
};
use rail_sim::types::{CommandResult, RunState, SimCommand};

fn window(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::init(cx).unwrap();
    });
    let art = Arc::new(ArtLibrary::load().unwrap());
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::new(Arc::default(), art, window, cx));
        *out.borrow_mut() = Some(shell.clone());
        base::Root::new(shell, window, cx)
    });
    let shell = built.borrow_mut().take().unwrap();
    frame(cx);
    (shell, cx)
}

fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn open(shell: &Entity<Shell>, source: Source, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open(source, window, cx));
    });
    frame(cx);
}

fn scenario() -> Source {
    let scenario = SCENARIOS.first().unwrap();
    Source::Scenario {
        scenario,
        timetable: scenario.default_timetable,
    }
}

fn session(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Entity<Session>> {
    cx.read(|cx| shell.read(cx).app().read(cx).session().cloned())
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    frame(cx);
    cx.update(|window, cx| window.click(id, cx));
    frame(cx);
}

fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
    frame(cx);
    cx.update(|window, _| window.try_find(id).is_some())
}

fn said(id: &'static str, cx: &mut VisualTestContext) -> String {
    frame(cx);
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

/// An engine that only writes down what it is told.
#[derive(Default, Clone)]
struct Fake {
    sent: Rc<RefCell<Vec<ToEngine>>>,
    replies: Rc<RefCell<Vec<Reply>>>,
    ended: Rc<Cell<usize>>,
}

struct Link {
    fake: Fake,
}

impl EngineLink for Link {
    fn send(&self, message: ToEngine) {
        self.fake.sent.borrow_mut().push(message);
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.fake.ended.set(self.fake.ended.get() + 1);
    }
}

impl Fake {
    fn install(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Self {
        let fake = Self::default();
        let inner = fake.clone();
        cx.update(|_, cx| {
            let app = shell.read(cx).app().clone();
            app.update(cx, |app, _| {
                app.engines = Rc::new(move |_, _, reply| {
                    inner.replies.borrow_mut().push(reply);
                    Box::new(Link {
                        fake: inner.clone(),
                    })
                });
            });
        });
        fake
    }

    fn say(&self, engine: usize, message: FromEngine, cx: &mut VisualTestContext) {
        (self.replies.borrow()[engine])(message);
        frame(cx);
    }

    fn commands(&self) -> Vec<SimCommand> {
        self.sent
            .borrow()
            .iter()
            .filter_map(|message| match message {
                ToEngine::Command { command, .. } => Some(command.clone()),
                _ => None,
            })
            .collect()
    }
}

#[derive(Default)]
struct Beeps(Cell<usize>);

impl Sound for Beeps {
    fn beep(&self) {
        self.0.set(self.0.get() + 1);
    }
}

/// Waits for an engine on its own thread.
fn wait(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    cx.executor().allow_parking();
    for _ in 0..1000 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the engine did not get there");
}

fn run_state(session: &Entity<Session>, cx: &mut VisualTestContext) -> Option<RunState> {
    cx.read(|cx| session.read(cx).view.as_ref().map(|view| view.run))
}

#[gpui_kit::test]
fn a_scenario_opens_a_session_that_the_keys_run(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    cx.executor().allow_parking();
    open(&shell, scenario(), cx);
    let session = session(&shell, cx).unwrap();
    wait(cx, |cx| run_state(&session, cx) == Some(RunState::Prestart));
    assert_eq!(
        cx.window_title().as_deref(),
        Some("Llandudno Junction \u{2014} rail-op-sim")
    );
    assert!(said("clock", cx).contains("\u{d7}1 \u{2014} Ready to start"));
    assert!(said("track-state", cx).ends_with("complete"));
    assert!(has("side-panel", cx));
    assert!(!has("needed", cx));

    cx.simulate_keystrokes("p");
    wait(cx, |cx| run_state(&session, cx) == Some(RunState::Running));
    assert!(said("clock", cx).ends_with("Running"));
    cx.simulate_keystrokes("p");
    wait(cx, |cx| run_state(&session, cx) == Some(RunState::Paused));
}

#[gpui_kit::test]
fn each_signalling_key_reaches_the_session(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let fake = Fake::install(&shell, cx);
    open(&shell, scenario(), cx);
    let session = session(&shell, cx).unwrap();

    cx.simulate_keystrokes("p . , shift-a");
    let commands = fake.commands();
    assert_eq!(commands.first(), Some(&SimCommand::Run));
    assert!(matches!(commands.get(1), Some(SimCommand::SetSpeed { .. })));
    assert!(matches!(commands.get(2), Some(SimCommand::SetSpeed { .. })));
    assert_eq!(commands.get(3), Some(&SimCommand::SetAllAutoRoutes));

    let armed = |cx: &mut VisualTestContext| cx.read(|cx| session.read(cx).cancel_armed);
    cx.simulate_keystrokes("c");
    assert!(armed(cx));
    cx.simulate_keystrokes("escape");
    assert!(!armed(cx));

    let shown = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let session = session.read(cx);
            (session.show_log, session.show_actions_due)
        })
    };
    cx.simulate_keystrokes("j k");
    assert_eq!(shown(cx), (false, false));
    // why: no train can be called on, so the key is dead.
    cx.simulate_keystrokes("shift-o");
    assert!(!cx.read(|cx| session.read(cx).call_on_armed));
}

fn bound(key: &'static str, contexts: &[&'static str], cx: &mut VisualTestContext) -> bool {
    let contexts: Vec<_> = contexts
        .iter()
        .map(|context| KeyContext::parse(context).unwrap())
        .collect();
    let keys = [Keystroke::parse(key).unwrap()];
    cx.update(|_, cx| {
        let keymap = cx.key_bindings();
        let (found, _) = keymap.borrow().bindings_for_input(&keys, &contexts);
        found
            .iter()
            .any(|binding| binding.action().name() == "rail::Run")
    })
}

#[gpui_kit::test]
fn keys_leave_a_field_alone(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    for key in ["p", "f", "=", "c", "left", "shift-a"] {
        assert!(bound(key, &["Rail"], cx), "{key}");
        assert!(!bound(key, &["Rail", "Input"], cx), "{key}");
    }
    assert!(bound("escape", &["Rail"], cx));
}

#[gpui_kit::test]
fn a_failed_engine_shows_why_and_the_window_lives_on(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let fake = Fake::install(&shell, cx);
    open(&shell, scenario(), cx);
    let session = session(&shell, cx).unwrap();
    fake.say(0, FromEngine::Ready, cx);
    fake.say(0, FromEngine::Error("The boiler burst.".to_owned()), cx);

    assert_eq!(said("session-error", cx), "The boiler burst.");
    cx.read(|cx| assert_eq!(session.read(cx).status, SessionStatus::Error));
    let map: Entity<MapView> = cx.read(|cx| shell.read(cx).map().clone());
    let before = cx.read(|cx| map.read(cx).camera());
    cx.simulate_keystrokes("= p");
    frame(cx);
    assert_ne!(cx.read(|cx| map.read(cx).camera()), before);
    assert!(fake.commands().is_empty());
}

#[gpui_kit::test]
fn opening_again_ends_the_session_before(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let fake = Fake::install(&shell, cx);
    open(&shell, scenario(), cx);
    let first = session(&shell, cx).unwrap().entity_id();
    assert_eq!(fake.ended.get(), 0);

    open(&shell, scenario(), cx);
    // why: the railway that is open is work, so replacing it is asked about.
    assert_eq!(fake.ended.get(), 0);
    click("replace-confirm", cx);
    assert_eq!(fake.ended.get(), 1);
    assert_ne!(session(&shell, cx).unwrap().entity_id(), first);
    // why: what the old engine still says reaches nobody.
    fake.say(0, FromEngine::Error("Too late.".to_owned()), cx);
    assert!(!has("session-error", cx));

    open(&shell, Source::Bundled, cx);
    click("replace-confirm", cx);
    // why: a railway opened by itself is there to be worked on.
    assert_eq!(fake.ended.get(), 2);
    assert!(session(&shell, cx).is_none());
    assert!(!has("side-panel", cx));
}

#[gpui_kit::test]
fn a_restart_takes_no_notice_of_the_engine_it_replaced(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let fake = Fake::install(&shell, cx);
    open(&shell, scenario(), cx);
    let session = session(&shell, cx).unwrap();
    session.update(cx, |session, cx| {
        session.restart();
        cx.notify();
    });
    frame(cx);
    assert_eq!((fake.replies.borrow().len(), fake.ended.get()), (2, 1));
    fake.say(0, FromEngine::Error("Too late.".to_owned()), cx);
    cx.read(|cx| assert_eq!(session.read(cx).status, SessionStatus::Loading));
    fake.say(1, FromEngine::Ready, cx);
    cx.read(|cx| assert_eq!(session.read(cx).status, SessionStatus::Ready));
}

#[gpui_kit::test]
fn a_railway_or_a_timetable_alone_says_what_is_needed(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    Fake::install(&shell, cx);
    assert!(!has("needed", cx));
    let folder =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/llandudno-junction");
    let timetable = folder.join("timetables/fri-0700-1100.yaml");
    open(&shell, Source::File(timetable.clone()), cx);
    assert_eq!(
        said("needed", cx),
        OperateBlocked::NoRailway.notice(AppMode::Operate)
    );

    open(&shell, Source::File(folder.join("railway.yaml")), cx);
    assert!(session(&shell, cx).is_none(), "a railway alone is edited");
    assert!(!has("needed", cx));
    click("mode-operate", cx);
    assert!(session(&shell, cx).is_some(), "the timetable was kept");

    let (other, cx) = window_again(cx);
    open(&other, Source::File(folder.join("railway.yaml")), cx);
    assert!(!has("needed", cx));
    click("mode-operate", cx);
    assert_eq!(
        said("needed", cx),
        OperateBlocked::NoTimetable.notice(AppMode::Operate)
    );
    click("open-needed", cx);
    let at = cx.read(|cx| other.read(cx).app().read(cx).mode());
    assert_eq!(at, AppMode::Timetable);
    open(&other, Source::File(timetable), cx);
    // why: the timetable replaces none, and the railway is kept, so nothing is asked.
    assert!(session(&other, cx).is_some());
}

/// A second window, for what starts with nothing open.
fn window_again(cx: &mut VisualTestContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let art = Arc::new(ArtLibrary::load().unwrap());
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let (_, cx) = cx.cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::new(Arc::default(), art, window, cx));
        *out.borrow_mut() = Some(shell.clone());
        base::Root::new(shell, window, cx)
    });
    let shell = built.borrow_mut().take().unwrap();
    frame(cx);
    (shell, cx)
}

#[gpui_kit::test]
fn a_new_warning_beeps_unless_the_sound_is_off(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let fake = Fake::install(&shell, cx);
    let beeps = Rc::new(Beeps::default());
    cx.update(|_, cx| {
        let app = shell.read(cx).app().clone();
        app.update(cx, |app, _| app.sound = beeps.clone());
    });
    open(&shell, scenario(), cx);
    let line = || {
        serde_json::from_value(serde_json::json!(
            {"time": 0, "level": "warning", "text": "SPAD", "screen": "SPAD"}
        ))
        .unwrap()
    };
    fake.say(0, FromEngine::Log(vec![line()]), cx);
    assert_eq!(beeps.0.get(), 1);
    cx.dispatch_action(Run(Command::Toggle(Toggle::WarningSound)));
    fake.say(0, FromEngine::Log(vec![line()]), cx);
    assert_eq!(beeps.0.get(), 1);
}

#[gpui_kit::test]
fn the_performance_log_is_saved_where_asked(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    cx.executor().allow_parking();
    open(&shell, scenario(), cx);
    let session = session(&shell, cx).unwrap();
    wait(cx, |cx| run_state(&session, cx).is_some());

    let path = std::env::temp_dir().join(format!("rail-log-{}.txt", std::process::id()));
    cx.dispatch_action(Run(Command::SaveLog));
    wait(cx, |cx| cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    wait(cx, |_| path.exists());
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(!written.is_empty());
    std::fs::remove_file(&path).unwrap();
    assert!(!has("load-problem-text", cx));

    cx.dispatch_action(Run(Command::SaveLog));
    wait(cx, |cx| cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(PathBuf::from("/nowhere/at/all/log.txt")));
    wait(cx, |cx| has("load-problem-text", cx));
    assert!(said("load-problem-text", cx).starts_with("The performance log could not be saved."));
}

#[gpui_kit::test]
fn the_list_of_keys_opens_closes_and_stills_the_keys_behind_it(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let fake = Fake::install(&shell, cx);
    open(&shell, scenario(), cx);

    cx.simulate_keystrokes("?");
    assert_eq!(said("shortcuts-dialog", cx), "Keyboard shortcuts");
    cx.simulate_keystrokes("p");
    assert!(fake.commands().is_empty());
    cx.simulate_keystrokes("escape");
    assert!(!has("shortcuts-dialog", cx));

    cx.update(|window, cx| window.click("shortcuts", cx));
    assert!(has("shortcuts-dialog", cx));
    cx.update(|window, cx| window.click("shortcuts-close", cx));
    assert!(!has("shortcuts-dialog", cx));
    cx.simulate_keystrokes("p");
    assert_eq!(fake.commands(), [SimCommand::Run]);
}

#[gpui_kit::test]
fn switches_and_theme_change_the_settings(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let settings = |cx: &mut VisualTestContext| -> Settings {
        cx.read(|cx| *shell.read(cx).app().read(cx).settings())
    };
    cx.simulate_keystrokes("i");
    assert!(settings(cx).show_track_info);

    cx.update(|window, cx| window.click("theme", cx));
    frame(cx);
    assert_eq!(settings(cx).theme, ThemeChoice::Dark);
    cx.update(|window, cx| window.click("theme", cx));
    assert_eq!(settings(cx).theme, ThemeChoice::Light);
}

#[gpui_kit::test]
fn the_menu_bar_has_the_web_apps_names(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    let names: Vec<_> = cx.update(|_, _| {
        rail_app::menus::menu_bar(&MenuState::default())
            .into_iter()
            .map(|menu| menu.name.to_string())
            .collect()
    });
    assert_eq!(
        names,
        [
            "rail-op-sim",
            "File",
            "Edit",
            "Tools",
            "Timetable",
            "Session",
            "Routes",
            "View",
            "Window",
            "Help"
        ]
    );
    assert_eq!(Command::Key(ShortcutId::ZoomIn).tooltip(), "Zoom in (=)");
}

#[gpui_kit::test]
fn a_click_on_a_signal_starts_a_route_and_escape_drops_it(cx: &mut TestAppContext) {
    let (shell, cx) = window(cx);
    let fake = Fake::install(&shell, cx);
    open(&shell, scenario(), cx);
    let session = session(&shell, cx).unwrap();
    let map: Entity<MapView> = cx.read(|cx| shell.read(cx).map().clone());
    for _ in 0..30 {
        cx.simulate_keystrokes("=");
    }
    let signal = cx.read(|cx| {
        let tracks = &map.read(cx).scene().tracks;
        tracks
            .iter()
            .find(|(_, track)| track.kind == TrackKind::Signal)
            .map(|(&at, _)| at)
            .unwrap()
    });
    cx.update(|_, cx| {
        map.update(cx, |map, cx| {
            let at = rail_core::timetable::Cell {
                gx: signal.0,
                gy: signal.1,
            };
            map.centre_on(at, cx);
        });
    });
    frame(cx);
    let at = cx.read(|cx| {
        let map = map.read(cx);
        let at = map
            .camera()
            .grid_to_screen(f64::from(signal.0), f64::from(signal.1));
        map.bounds().origin + point(px(at.x as f32), px(at.y as f32))
    });
    cx.simulate_click(at, Modifiers::default());
    frame(cx);
    let Some(ToEngine::Command { id, command }) = fake.sent.borrow().last().cloned() else {
        panic!("nothing was sent");
    };
    assert!(matches!(command, SimCommand::CheckRouteStart { .. }));
    let result = CommandResult::done();
    fake.say(0, FromEngine::CommandResult { id, result }, cx);
    assert!(cx.read(|cx| session.read(cx).route_start.is_some()));

    cx.simulate_keystrokes("escape");
    assert!(cx.read(|cx| session.read(cx).route_start.is_none()));
}
