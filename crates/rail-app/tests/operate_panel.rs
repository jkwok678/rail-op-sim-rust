//! The operate panel: what it shows of a session and what its buttons ask.

#![cfg(test)]

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, LazyLock},
};

use gpui_kit::{
    AppContext as _, Entity, ScrollDelta, TestAppContext, VisualTestContext, base, point, px, size,
    test::TestWindowExt as _,
};
use rail_app::{
    art::ArtLibrary,
    map_view::MapView,
    operate::Reply,
    railway::Source,
    shell::{self, Shell},
};
use rail_core::{map::RailMap, timetable::Timetable};
use rail_session::{
    documents::SCENARIOS,
    engine_thread::EngineLink,
    messages::{FromEngine, ToEngine},
    session::Session,
};
use rail_sim::{
    disruptions::DisruptionLevel,
    engine::{Engine, EngineOptions},
    types::{CommandResult, LogLine, RouteKind, RunState, SimCommand},
    view_types::SimView,
};

/// An engine that only writes down what it is told.
#[derive(Default, Clone)]
struct Fake {
    sent: Rc<RefCell<Vec<ToEngine>>>,
    replies: Rc<RefCell<Vec<Reply>>>,
}

impl EngineLink for Fake {
    fn send(&self, message: ToEngine) {
        self.sent.borrow_mut().push(message);
    }
}

struct Panel<'a> {
    cx: &'a mut VisualTestContext,
    shell: Entity<Shell>,
    session: Entity<Session>,
    fake: Fake,
}

/// Some minutes into the first scenario, so there are trains to list.
static PLAYED: LazyLock<SimView> = LazyLock::new(|| {
    let folder =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/llandudno-junction");
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    let map = RailMap::from_yaml(&read("railway.yaml")).unwrap();
    let timetable = Timetable::from_yaml(&read("timetables/fri-0700-1100.yaml")).unwrap();
    let mut engine = Engine::new(EngineOptions::new(&map, timetable)).unwrap();
    engine.handle(SimCommand::Run);
    for second in 0..20 * 60 {
        if second % 30 == 0 {
            engine.handle(SimCommand::SetAllAutoRoutes);
        }
        engine.advance(1.0);
        while let Some(message) = engine.view().message {
            engine.handle(SimCommand::Acknowledge { id: message.id });
        }
    }
    engine.view()
});

fn view(run: RunState) -> SimView {
    SimView {
        run,
        ..PLAYED.clone()
    }
}

impl<'a> Panel<'a> {
    fn open(cx: &'a mut TestAppContext) -> Self {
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
        cx.simulate_resize(size(px(1400.), px(900.)));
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
            let source = Source::Scenario {
                scenario,
                timetable: scenario.default_timetable,
            };
            shell.update(cx, |shell, cx| shell.open(source, window, cx));
        });
        cx.run_until_parked();
        let session = cx.read(|cx| shell.read(cx).app().read(cx).session().cloned());
        let mut panel = Self {
            cx,
            shell,
            session: session.unwrap(),
            fake,
        };
        panel.frame();
        panel
    }

    fn frame(&mut self) {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.render_frame(cx));
    }

    fn say(&mut self, message: FromEngine) {
        let at = self.fake.replies.borrow().len() - 1;
        (self.fake.replies.borrow()[at])(message);
        self.frame();
    }

    fn ready(&mut self, view: SimView) {
        self.say(FromEngine::Ready);
        self.show(view);
    }

    fn show(&mut self, view: SimView) {
        self.say(FromEngine::View(Arc::new(view)));
    }

    fn click(&mut self, id: impl Into<String>) {
        let id = gpui_kit::SharedString::from(id.into());
        self.cx.update(|window, cx| window.click(id, cx));
        self.frame();
    }

    fn has(&mut self, id: impl Into<String>) -> bool {
        let id = gpui_kit::SharedString::from(id.into());
        self.cx.update(|window, _| window.try_find(id).is_some())
    }

    fn said(&mut self, id: &'static str) -> String {
        self.cx
            .update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
    }

    fn disabled(&mut self, id: &'static str) -> bool {
        self.cx
            .update(|window, _| window.find(id).disabled() == Some(true))
    }

    fn commands(&self) -> Vec<SimCommand> {
        self.fake
            .sent
            .borrow()
            .iter()
            .filter_map(|message| match message {
                ToEngine::Command { command, .. } => Some(command.clone()),
                _ => None,
            })
            .collect()
    }

    fn sent(&self) -> Option<SimCommand> {
        self.commands().pop()
    }

    fn answer(&mut self, result: CommandResult) {
        let id = self
            .fake
            .sent
            .borrow()
            .iter()
            .rev()
            .find_map(|message| match message {
                ToEngine::Command { id, .. } => Some(*id),
                _ => None,
            })
            .unwrap();
        self.say(FromEngine::CommandResult { id, result });
    }

    fn map(&mut self) -> Entity<MapView> {
        self.cx.read(|cx| self.shell.read(cx).map().clone())
    }

    fn scroll(&mut self, id: &'static str, by: f32) {
        self.cx.update(|window, cx| {
            window.scroll(id, ScrollDelta::Pixels(point(px(0.), px(by))), cx);
        });
        self.frame();
    }
}

#[gpui_kit::test]
fn before_the_engine_answers_nothing_can_be_done(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    assert_eq!(panel.said("clock-time"), "--:--:--");
    assert_eq!(panel.said("run-state"), "Loading");
    assert_eq!(panel.said("trains-starting"), "Starting the simulation…");
    for id in ["run-pause", "slower", "faster", "save-log"] {
        assert!(panel.disabled(id), "{id}");
    }
    assert!(!panel.has("toggle-summary"));
    assert!(!panel.has("jump-set"));
}

#[gpui_kit::test]
fn the_clock_runs_pauses_and_changes_speed(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Prestart));
    assert_eq!(panel.said("run-state"), "Ready to start");
    panel.click("run-pause");
    assert_eq!(panel.sent(), Some(SimCommand::Run));
    panel.show(view(RunState::Running));
    panel.click("run-pause");
    assert_eq!(panel.sent(), Some(SimCommand::Pause));

    panel.click("faster");
    assert!(matches!(panel.sent(), Some(SimCommand::SetSpeed { speed }) if speed > 1.0));
    panel.click("slower");
    assert!(matches!(panel.sent(), Some(SimCommand::SetSpeed { speed }) if speed < 1.0));
    panel.show(SimView {
        speed: 0.25,
        ..view(RunState::Running)
    });
    assert_eq!(panel.said("clock-speed"), "×¼");
}

#[gpui_kit::test]
fn the_clock_is_moved_on_only_before_the_start_or_paused(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Running));
    assert!(!panel.has("+1m"));
    panel.show(view(RunState::Paused));
    assert!(!panel.has("jump-set"));
    panel.click("+1m");
    panel.click("+10m");
    assert!(panel.said("jump-preview").starts_with("New time "));
    panel.click("jump-reset");
    assert!(!panel.has("jump-set"));
    panel.click("+1h");
    panel.click("+1m");
    panel.click("jump-set");
    assert_eq!(panel.sent(), Some(SimCommand::JumpClock { minutes: 61.0 }));
    assert!(!panel.has("jump-set"));

    panel.click("+1m");
    panel.show(view(RunState::Running));
    panel.show(view(RunState::Paused));
    // why: running again drops a jump that was not set.
    assert!(!panel.has("jump-set"));
}

#[gpui_kit::test]
fn each_route_kind_is_chosen_and_cancelling_replaces_it(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Running));
    for (id, kind) in [
        ("Automatic", RouteKind::Auto),
        ("Unrestricted", RouteKind::Unrestricted),
        ("Preferred", RouteKind::Preferred),
    ] {
        panel.click(id);
        assert_eq!(panel.cx.read(|cx| panel.session.read(cx).route_kind), kind);
    }
    panel.click("cancel-route");
    assert!(panel.cx.read(|cx| panel.session.read(cx).cancel_armed));
    assert!(
        panel
            .said("route-hint")
            .starts_with("Right-click a route's start")
    );
    panel.click("set-all");
    assert_eq!(panel.sent(), Some(SimCommand::SetAllAutoRoutes));
    panel.show(view(RunState::Paused));
    assert!(panel.disabled("set-all"));
}

#[gpui_kit::test]
fn calling_on_is_offered_only_when_a_train_can_take_it(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    let mut running = view(RunState::Running);
    for train in &mut running.trains {
        train.calling_on_allowed = false;
    }
    panel.ready(running.clone());
    assert!(panel.disabled("call-on"));
    running.trains.first_mut().unwrap().calling_on_allowed = true;
    panel.show(running);
    assert!(!panel.disabled("call-on"));
    panel.click("call-on");
    assert!(panel.cx.read(|cx| panel.session.read(cx).call_on_armed));
}

#[gpui_kit::test]
fn a_refusal_is_said_until_something_else_is_done(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Running));
    assert!(!panel.has("notice"));
    panel.click("set-all");
    panel.answer(CommandResult::refused("No route could be set."));
    assert_eq!(panel.said("notice"), "No route could be set.");
    panel.click("set-all");
    panel.answer(CommandResult::done());
    assert!(!panel.has("notice"));
}

#[gpui_kit::test]
fn disruptions_are_set_from_their_section(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    let mut prestart = view(RunState::Prestart);
    prestart.disruptions.train_failure_hours = 0.0;
    panel.ready(prestart);
    assert!(!panel.has("delays-Minor"));
    panel.click("toggle-disruptions");
    panel.click("delays-Minor");
    assert_eq!(
        panel.sent(),
        Some(SimCommand::SetDelayMode {
            mode: DisruptionLevel::Minor
        })
    );
    panel.click("failures-Major");
    assert_eq!(
        panel.sent(),
        Some(SimCommand::SetFailureMode {
            mode: DisruptionLevel::Major
        })
    );
}

#[gpui_kit::test]
fn the_failure_rate_keeps_only_the_digits_typed(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    let mut prestart = view(RunState::Prestart);
    prestart.disruptions.train_failure_hours = 0.0;
    panel.ready(prestart.clone());
    panel.click("toggle-disruptions");
    let rates = |panel: &Panel| -> Vec<f64> {
        panel
            .commands()
            .iter()
            .filter_map(|command| match command {
                SimCommand::SetTrainFailureRate { hours } => Some(*hours),
                _ => None,
            })
            .collect()
    };
    panel.click("failure-rate");
    // why: a letter typed in the box must not reach the window's keys.
    panel.cx.simulate_input("p");
    panel.frame();
    assert_eq!(rates(&panel).last(), Some(&0.0));
    panel.cx.simulate_input("12j345");
    panel.frame();
    assert_eq!(rates(&panel).last(), Some(&1234.0));
    assert!(panel.cx.read(|cx| panel.session.read(cx).show_log));
    assert_eq!(panel.commands().len(), rates(&panel).len());

    let mut running = view(RunState::Running);
    running.disruptions.train_failure_hours = 1234.0;
    panel.show(running.clone());
    assert!(!panel.has("failure-rate"));
    assert_eq!(panel.said("failure-hours"), "1234");
    running.disruptions.train_failure_hours = 0.0;
    panel.show(running);
    assert!(!panel.has("failure-hours"));
}

#[gpui_kit::test]
fn a_train_is_shown_on_the_map_or_gets_its_menu(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Running));
    let train = PLAYED.trains.first().unwrap();
    let id = format!("train-{}", train.id.0);
    let map = panel.map();
    let before = panel.cx.read(|cx| map.read(cx).camera());
    panel.click(id.clone());
    assert_ne!(panel.cx.read(|cx| map.read(cx).camera()), before);

    let row = gpui_kit::SharedString::from(id);
    panel.cx.update(|window, cx| window.right_click(row, cx));
    panel.frame();
    let menu = panel.cx.read(|cx| panel.session.read(cx).train_menu);
    assert_eq!(menu.map(|menu| menu.train_id), Some(train.id));
}

#[gpui_kit::test]
fn an_action_due_is_shown_on_the_map(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    let mut running = view(RunState::Running);
    let train = running.trains.first().unwrap().id;
    running.actions_due = vec![
        serde_json::from_value(serde_json::json!(
            {"headcode": "1A01", "due": "now", "delayed": false, "where": {"trainId": train.0}}
        ))
        .unwrap(),
    ];
    panel.ready(running.clone());
    let map = panel.map();
    let before = panel.cx.read(|cx| map.read(cx).camera());
    panel.click(format!("due-train-{}", train.0));
    assert_ne!(panel.cx.read(|cx| map.read(cx).camera()), before);

    running.actions_due.clear();
    panel.show(running);
    assert_eq!(panel.said("nothing-due"), "Nothing due.");
    panel.click("toggle-actions");
    assert!(!panel.has("nothing-due"));
}

#[gpui_kit::test]
fn the_summary_opens_under_its_headline(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Running));
    assert!(panel.said("summary-headline").contains("on time"));
    assert!(!panel.has("score"));
    panel.click("toggle-summary");
    assert!(panel.has("score"));
}

fn lines(range: std::ops::Range<u32>) -> Vec<LogLine> {
    range
        .map(|n| {
            serde_json::from_value(serde_json::json!(
                {"time": 0, "level": "info", "text": format!("Line {n}")}
            ))
            .unwrap()
        })
        .collect()
}

#[gpui_kit::test]
fn the_log_follows_the_newest_line_unless_scrolled_up(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Running));
    panel.say(FromEngine::Log(lines(1..101)));
    panel.frame();
    assert!(panel.has("log-100"));
    assert!(!panel.has("log-1"));
    panel.say(FromEngine::Log(lines(101..111)));
    assert!(panel.has("log-110"));

    panel.scroll("performance-log", 600.);
    assert!(!panel.has("log-110"));
    panel.say(FromEngine::Log(lines(111..121)));
    assert!(!panel.has("log-120"));

    // why: the list measures lines as they come into view, so the end is reached in turns, as by a wheel.
    for _ in 0..3 {
        panel.scroll("performance-log", -5000.);
    }
    panel.say(FromEngine::Log(lines(121..131)));
    assert!(panel.has("log-130"));

    panel.click("toggle-log");
    assert!(!panel.has("performance-log"));
    panel.click("toggle-log");
    panel.frame();
    assert!(panel.has("log-130"));

    // why: past the limit the oldest go, and the newest is still in view.
    panel.say(FromEngine::Log(lines(131..2500)));
    panel.frame();
    assert!(panel.has("log-2499"));
}

#[gpui_kit::test]
fn a_failed_engine_offers_a_restart(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Running));
    panel.say(FromEngine::Error("The boiler burst.".to_owned()));
    assert_eq!(panel.said("panel-error"), "The boiler burst.");
    assert!(panel.disabled("run-pause"));
    panel.click("restart-session");
    assert_eq!(panel.fake.replies.borrow().len(), 2);
    assert_eq!(panel.said("trains-starting"), "Starting the simulation…");
}

#[gpui_kit::test]
fn every_section_can_be_reached_in_a_short_window(cx: &mut TestAppContext) {
    let mut panel = Panel::open(cx);
    panel.ready(view(RunState::Paused));
    panel.click("toggle-disruptions");
    panel.click("toggle-summary");
    panel.cx.simulate_resize(size(px(1000.), px(600.)));
    panel.frame();
    panel.scroll("operate-panel", -2000.);
    let bottom = panel
        .cx
        .update(|window, _| window.find("performance-log").bounds().bottom());
    assert!(bottom <= px(600.), "{bottom:?}");
}
