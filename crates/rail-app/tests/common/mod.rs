//! A window on a folder of saves, with a fake engine or a real one.

// why: each test file uses its own part of this.
#![allow(dead_code)]

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, base, test::TestWindowExt as _,
};
use rail_app::{
    art::ArtLibrary,
    operate::Reply,
    shell::{self, Shell},
};
use rail_session::{
    documents::{DocumentFileFormat, SCENARIOS, load_scenario},
    engine_thread::EngineLink,
    messages::{FromEngine, SessionSource, ToEngine},
    saves::{AppMode, SaveContents, SaveStore, SavedDocuments, new_save_id},
    session::Session,
};
use rail_sim::{
    engine::{Engine, EngineOptions},
    snapshot::EngineSnapshot,
    types::SimCommand,
};

/// A folder of saves that goes with the test.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        Self(std::env::temp_dir().join(format!("rail-window-{}", new_save_id())))
    }

    pub fn store(&self) -> SaveStore {
        SaveStore::new(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if self.0.is_file() {
            let _ = std::fs::remove_file(&self.0);
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn documents() -> SavedDocuments {
    let scenario = SCENARIOS.first().unwrap();
    let (railway, timetable) = load_scenario(scenario, scenario.default_timetable).unwrap();
    SavedDocuments {
        name: railway.name,
        railway: railway.map,
        timetable: timetable.timetable,
        save_format: DocumentFileFormat::Yaml,
    }
}

/// The scenario, played for two minutes.
pub fn snapshot() -> Arc<EngineSnapshot> {
    let scenario = SCENARIOS.first().unwrap();
    let (railway, timetable) = load_scenario(scenario, scenario.default_timetable).unwrap();
    let mut engine = Engine::new(EngineOptions::new(
        &railway.map,
        timetable.timetable.as_ref().clone(),
    ))
    .unwrap();
    engine.handle(SimCommand::Run);
    engine.advance(120.0);
    Arc::new(engine.snapshot())
}

pub fn write(folder: &Folder, id: &str, name: &str) {
    let snapshot = snapshot();
    folder
        .store()
        .write(id, name, |_| {
            SaveContents::new(AppMode::Operate, false, Some(snapshot), Some(documents()))
        })
        .unwrap();
}

pub fn start(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::init(cx).unwrap();
    });
}

pub fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

/// A window as `main` makes it: saves kept in `folder`, the welcome screen up.
pub fn window<'a>(
    folder: &Path,
    fake: Option<&Fake>,
    cx: &'a mut TestAppContext,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    let art = Arc::new(ArtLibrary::load().unwrap());
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let folder = folder.to_path_buf();
    let engines = fake.map(Fake::engines);
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| {
            let mut shell = Shell::new(Arc::default(), art, window, cx);
            let app = shell.app().clone();
            if let Some(engines) = engines {
                app.update(cx, |app, _| app.engines = engines);
            }
            shell.keep_saves_in(folder, window, cx);
            app.update(cx, |app, cx| app.set_home_open(true, cx));
            shell
        });
        *out.borrow_mut() = Some(shell.clone());
        base::Root::new(shell, window, cx)
    });
    let shell = built.borrow_mut().take().unwrap();
    frame(cx);
    (shell, cx)
}

#[derive(Clone, Default)]
pub struct Fake {
    pub sent: Rc<RefCell<Vec<ToEngine>>>,
    pub sources: Rc<RefCell<Vec<SessionSource>>>,
    pub replies: Rc<RefCell<Vec<Reply>>>,
    pub ended: Rc<Cell<usize>>,
}

struct Link(Fake);

impl EngineLink for Link {
    fn send(&self, message: ToEngine) {
        self.0.sent.borrow_mut().push(message);
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.0.ended.set(self.0.ended.get() + 1);
    }
}

impl Fake {
    fn engines(&self) -> rail_app::operate::Engines {
        let inner = self.clone();
        Rc::new(move |source, _, reply| {
            inner.sources.borrow_mut().push(source);
            inner.replies.borrow_mut().push(reply);
            Box::new(Link(inner.clone()))
        })
    }

    /// The engine of the latest session says something.
    pub fn say(&self, message: FromEngine, cx: &mut VisualTestContext) {
        (self.replies.borrow().last().unwrap())(message);
        frame(cx);
    }
}

pub fn session(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Entity<Session>> {
    cx.read(|cx| shell.read(cx).app().read(cx).session().cloned())
}

pub fn has(id: impl Into<gpui_kit::SharedString>, cx: &mut VisualTestContext) -> bool {
    let id: gpui_kit::SharedString = id.into();
    cx.update(|window, _| !window.find_all(id).is_empty())
}

pub fn click(id: impl Into<gpui_kit::SharedString>, cx: &mut VisualTestContext) {
    let id: gpui_kit::SharedString = id.into();
    cx.update(|window, cx| window.click(id, cx));
    frame(cx);
}

/// Lets the autosave's wait pass.
pub fn pass(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(2));
    frame(cx);
}
