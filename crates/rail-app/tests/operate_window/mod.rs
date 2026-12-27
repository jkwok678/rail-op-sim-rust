//! A window operating a scenario on an engine that only writes down what it is told.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, base, test::TestWindowExt as _,
};
use rail_app::{
    art::ArtLibrary,
    operate::Reply,
    railway::Source,
    shell::{self, Shell},
};
use rail_session::{
    documents::SCENARIOS,
    engine_thread::EngineLink,
    messages::{FromEngine, ToEngine},
    session::Session,
};
use rail_sim::{
    disruptions::DisruptionLevel,
    types::{Counters, RunState, ScoringBasis, SimCommand, TrainId, TrainStatus},
    view_types::{DisruptionsView, SignallerMode, SimView, TrainView},
};

#[derive(Default, Clone)]
pub struct Fake {
    pub sent: Rc<RefCell<Vec<ToEngine>>>,
    replies: Rc<RefCell<Vec<Reply>>>,
}

impl EngineLink for Fake {
    fn send(&self, message: ToEngine) {
        self.sent.borrow_mut().push(message);
    }
}

impl Fake {
    pub fn commands(&self) -> Vec<SimCommand> {
        self.sent
            .borrow()
            .iter()
            .filter_map(|message| match message {
                ToEngine::Command { command, .. } => Some(command.clone()),
                _ => None,
            })
            .collect()
    }

    /// The commands since the last time they were taken.
    pub fn take(&self) -> Vec<SimCommand> {
        let taken = self.commands();
        self.sent.borrow_mut().clear();
        taken
    }
}

pub struct Window {
    pub shell: Entity<Shell>,
    pub session: Entity<Session>,
    pub fake: Fake,
}

pub fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

pub fn open(cx: &mut TestAppContext) -> (Window, &mut VisualTestContext) {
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
    let fake = Fake::default();
    let inner = fake.clone();
    cx.update(|window, cx| {
        let app = shell.read(cx).app().clone();
        app.update(cx, |app, _| {
            app.engines = Rc::new(move |_, _, reply| {
                inner.replies.borrow_mut().push(reply);
                Box::new(inner.clone())
            });
        });
        let scenario = SCENARIOS.first().unwrap();
        shell.update(cx, |shell, cx| {
            let source = Source::Scenario {
                scenario,
                timetable: scenario.default_timetable,
            };
            shell.open(source, window, cx);
        });
    });
    frame(cx);
    let session = cx.read(|cx| shell.read(cx).app().read(cx).session().cloned().unwrap());
    let window = Window {
        shell,
        session,
        fake,
    };
    window.say(FromEngine::Ready, cx);
    (window, cx)
}

impl Window {
    pub fn say(&self, message: FromEngine, cx: &mut VisualTestContext) {
        (self.fake.replies.borrow()[0])(message);
        frame(cx);
    }

    pub fn show(&self, view: SimView, cx: &mut VisualTestContext) {
        self.say(FromEngine::View(Arc::new(view)), cx);
    }

    pub fn act(&self, cx: &mut VisualTestContext, act: impl FnOnce(&mut Session)) {
        cx.update(|_, cx| {
            self.session.update(cx, |session, cx| {
                act(session);
                cx.notify();
            });
        });
        frame(cx);
    }
}

pub fn has(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) -> bool {
    frame(cx);
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some())
}

pub fn said(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) -> String {
    frame(cx);
    let id = id.into();
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

pub fn click(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) {
    frame(cx);
    let id = id.into();
    cx.update(|window, cx| window.click(id, cx));
    frame(cx);
}

pub fn train() -> TrainView {
    TrainView {
        id: TrainId(1),
        headcode: "1A01".to_owned(),
        long_service_ref: None,
        description: String::new(),
        status: TrainStatus::Running,
        wait: None,
        speed_kmh: 0.0,
        segs: Vec::new(),
        next: String::new(),
        timetable_index: 0,
        arrived: false,
        working_done: false,
        signaller_control: false,
        signaller_mode: SignallerMode::Stop,
        can_restore_timetable: false,
        follow_on_service_ref: None,
        reminder: None,
        calling_on_allowed: false,
        random_delay_mins: None,
        failed: false,
        train_ahead: false,
    }
}

pub fn view(run: RunState, trains: Vec<TrainView>) -> SimView {
    SimView {
        time: 6.0 * 3600.0,
        run,
        speed: 1.0,
        message: None,
        signals: Vec::new(),
        points: Vec::new(),
        level_crossings: Vec::new(),
        routes: Vec::new(),
        locked_routes: Vec::new(),
        pending_route: None,
        trains,
        arrivals: Vec::new(),
        upcoming: Vec::new(),
        actions_due: Vec::new(),
        counters: Counters::default(),
        scoring: ScoringBasis::default(),
        disruptions: DisruptionsView {
            delays: DisruptionLevel::None,
            train_failure_hours: 0.0,
            failures: DisruptionLevel::None,
        },
        failures: Vec::new(),
    }
}
