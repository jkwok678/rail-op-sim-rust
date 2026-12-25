use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;

use rail_core::map::RailMap;
use rail_core::timetable::Timetable;
use rail_sim::types::RunState;

use super::*;
use crate::messages::RequestId;

const RAILWAY: &str = include_str!("../../../../scenarios/passing-loop/railway.yaml");
const EMPTY: &str = "version: 1\nstartTime: 21600\nservices: []\n";
const START: f64 = 6.0 * 3600.0;

fn source(map: RailMap, snapshot: Option<EngineSnapshot>) -> SessionSource {
    SessionSource {
        map: Arc::new(map),
        timetable: Arc::new(Timetable::from_yaml(EMPTY).unwrap()),
        snapshot: snapshot.map(Arc::new),
    }
}

fn line() -> SessionSource {
    source(RailMap::from_yaml(RAILWAY).unwrap(), None)
}

type Received = Rc<RefCell<Vec<FromEngine>>>;

struct Driven<E> {
    host: Host<E, Box<dyn Fn(FromEngine)>>,
    received: Received,
    now: Duration,
    id: u64,
}

impl<E: Sim> Driven<E> {
    fn new(make: impl FnOnce() -> Result<E, String>) -> Self {
        let received = Received::default();
        let sink = Rc::clone(&received);
        let send: Box<dyn Fn(FromEngine)> = Box::new(move |m| sink.borrow_mut().push(m));
        let mut host = Host::new(send);
        host.load(Duration::ZERO, make);
        Self {
            host,
            received,
            now: Duration::ZERO,
            id: 0,
        }
    }

    fn command(&mut self, command: SimCommand) {
        self.id += 1;
        let id = RequestId(self.id);
        self.host
            .receive(self.now, ToEngine::Command { id, command });
    }

    fn send(&mut self, message: ToEngine) {
        self.host.receive(self.now, message);
    }

    /// Returns how many frames ran.
    fn advance(&mut self, ms: u64) -> usize {
        let end = self.now + Duration::from_millis(ms);
        let mut frames = 0;
        while let Some(at) = self.host.next_wake().filter(|&at| at <= end) {
            self.now = self.now.max(at);
            self.host.frame(self.now);
            frames += 1;
        }
        self.now = end;
        frames
    }

    fn views(&self) -> Vec<Arc<SimView>> {
        let received = self.received.borrow();
        received
            .iter()
            .filter_map(|m| match m {
                FromEngine::View(view) => Some(Arc::clone(view)),
                _ => None,
            })
            .collect()
    }

    fn latest_view(&self) -> Arc<SimView> {
        self.views().pop().unwrap()
    }

    fn snapshots(&self) -> usize {
        let received = self.received.borrow();
        received
            .iter()
            .filter(|m| matches!(m, FromEngine::Snapshot(_)))
            .count()
    }

    fn last(&self) -> FromEngine {
        self.received.borrow().last().cloned().unwrap()
    }
}

fn open(source: SessionSource) -> Driven<Engine> {
    Driven::new(move || build(&source, 0))
}

#[test]
fn loads_a_railway_and_publishes_its_view() {
    let host = open(line());
    assert_eq!(host.received.borrow().first(), Some(&FromEngine::Ready));
    assert_eq!(host.latest_view().run, RunState::Prestart);
}

#[test]
fn answers_commands_and_runs_the_clock_at_the_chosen_speed() {
    let mut host = open(line());
    host.command(SimCommand::SetSpeed { speed: 4.0 });
    host.command(SimCommand::Run);
    assert!(host.received.borrow().contains(&FromEngine::CommandResult {
        id: RequestId(2),
        result: CommandResult::done(),
    }));
    host.advance(1000);
    let time = host.latest_view().time;
    assert!(time > START + 3.0, "{time}");
    assert!(time <= START + 4.01, "{time}");
}

#[test]
fn a_late_frame_moves_the_clock_a_quarter_second_at_most() {
    let mut host = open(line());
    host.command(SimCommand::Run);
    host.host.frame(Duration::from_secs(60));
    let time = host.latest_view().time;
    assert!(time <= START + 0.25, "{time}");
}

#[test]
fn publishes_only_changed_views() {
    let mut host = open(line());
    let before = host.views().len();
    host.advance(1000);
    assert_eq!(host.views().len(), before);
    host.command(SimCommand::SetSpeed { speed: 4.0 });
    assert_eq!(host.views().len(), before + 1);
}

#[test]
fn publishes_ten_views_a_second_while_running() {
    let mut host = open(line());
    host.command(SimCommand::Run);
    let before = host.views().len();
    host.advance(1000);
    let views = host.views().len() - before;
    assert!((8..=10).contains(&views), "{views}");
}

#[test]
fn sleeps_while_nothing_can_change() {
    let mut host = open(line());
    // why: the one snapshot still owed after a load, five seconds in.
    assert_eq!(host.host.next_wake(), Some(SNAPSHOT));
    assert_eq!(host.advance(60_000), 1);
    assert_eq!(host.snapshots(), 1);
    assert_eq!(host.host.next_wake(), None);

    host.command(SimCommand::Run);
    assert!(host.advance(1000) > 50);
    host.command(SimCommand::Pause);
    assert_eq!(host.host.next_wake(), None);
}

#[test]
fn time_spent_asleep_does_not_move_the_clock() {
    let mut host = open(line());
    host.advance(60_000);
    host.command(SimCommand::Run);
    host.advance(100);
    let time = host.latest_view().time;
    assert!(time <= START + 0.11, "{time}");
}

#[test]
fn starts_again_from_the_whole_view_on_another_load() {
    let mut host = open(line());
    host.command(SimCommand::Run);
    host.advance(500);
    host.received.borrow_mut().clear();
    let source = line();
    host.host.load(host.now, move || build(&source, 0));
    assert_eq!(host.views().len(), 1);
    assert_eq!(host.latest_view().run, RunState::Prestart);
}

#[test]
fn sends_a_snapshot_after_a_command_and_every_few_seconds_while_it_changes() {
    let mut host = open(line());
    let before = host.snapshots();
    host.command(SimCommand::Run);
    assert_eq!(host.snapshots(), before + 1);
    host.advance(1000);
    assert_eq!(host.snapshots(), before + 1);
    host.advance(5000);
    assert_eq!(host.snapshots(), before + 2);
}

#[test]
fn sends_the_session_as_it_is_now_when_asked_without_touching_it() {
    let mut host = open(line());
    host.command(SimCommand::Run);
    host.advance(1000);
    let before = host.received.borrow().len();
    host.send(ToEngine::RequestSnapshot { id: RequestId(2) });
    {
        let received = host.received.borrow();
        let sent = &received.get(before..).unwrap();
        assert!(matches!(
            sent,
            [FromEngine::Snapshot(snapshot), FromEngine::CommandResult { result, .. }]
                if snapshot.state.run == RunState::Running && result.ok
        ));
    }
    // why: nothing has changed since, so the one already sent still stands.
    let snapshots = host.snapshots();
    host.send(ToEngine::RequestSnapshot { id: RequestId(3) });
    assert_eq!(host.snapshots(), snapshots);
    assert!(matches!(host.last(), FromEngine::CommandResult { .. }));
    host.advance(200);
    assert_eq!(host.latest_view().run, RunState::Running);
}

#[test]
fn sends_every_line_of_the_log_when_asked() {
    let mut host = open(line());
    host.send(ToEngine::RequestLog { id: RequestId(4) });
    assert_eq!(
        host.last(),
        FromEngine::FullLog {
            id: RequestId(4),
            lines: Vec::new(),
            cut: false,
        }
    );
}

#[test]
fn resumes_a_loaded_snapshot_paused_at_its_clock_time() {
    let source = line();
    let mut engine = build(&source, 0).unwrap();
    Engine::handle(&mut engine, SimCommand::Run);
    Engine::advance(&mut engine, 120.0);
    let time = engine.state().time;
    let host = open(SessionSource {
        snapshot: Some(Arc::new(Engine::snapshot(&engine))),
        ..source
    });
    let view = host.latest_view();
    assert_eq!(view.run, RunState::Paused);
    assert_eq!(view.time, time);
}

#[test]
fn ends_the_session_when_the_snapshot_belongs_to_another_railway() {
    let other = build(&source(RailMap::new(), None), 0).unwrap();
    let host = open(SessionSource {
        snapshot: Some(Arc::new(Engine::snapshot(&other))),
        ..line()
    });
    assert_eq!(
        host.last(),
        FromEngine::Error("The saved session belongs to a different railway.".to_owned())
    );
    assert!(host.host.ended());
}

/// An engine that panics, or blocks, where a test says.
struct Faulty {
    engine: Engine,
    advance: bool,
    handle: bool,
    view: bool,
    stuck: Option<mpsc::Receiver<()>>,
}

impl Faulty {
    fn new() -> Self {
        Self {
            engine: build(&line(), 0).unwrap(),
            advance: false,
            handle: false,
            view: false,
            stuck: None,
        }
    }
}

impl Sim for Faulty {
    fn handle(&mut self, command: SimCommand) -> CommandResult {
        assert!(!self.handle, "handle blew up");
        if let Some(release) = &self.stuck {
            let _ = release.recv();
        }
        Sim::handle(&mut self.engine, command)
    }

    fn advance(&mut self, seconds: f64) {
        assert!(!self.advance, "advance blew up");
        Sim::advance(&mut self.engine, seconds);
    }

    fn ticking(&self) -> bool {
        self.engine.ticking()
    }

    fn version(&self) -> u64 {
        Sim::version(&self.engine)
    }

    fn view(&self) -> SimView {
        assert!(!self.view, "view blew up");
        Sim::view(&self.engine)
    }

    fn drain_log(&mut self) -> Vec<LogLine> {
        Sim::drain_log(&mut self.engine)
    }

    fn drain_timetables(&mut self) -> IndexMap<TrainId, Vec<TrainTimetableRow>> {
        Sim::drain_timetables(&mut self.engine)
    }

    fn snapshot(&self) -> EngineSnapshot {
        Sim::snapshot(&self.engine)
    }

    fn full_log(&self) -> (Vec<LogLine>, bool) {
        Sim::full_log(&self.engine)
    }
}

fn error(message: &str) -> FromEngine {
    FromEngine::Error(message.to_owned())
}

#[test]
fn a_frame_that_panics_ends_the_session() {
    let mut host = Driven::new(|| Ok(Faulty::new()));
    host.command(SimCommand::Run);
    host.host.engine.as_mut().unwrap().advance = true;
    host.advance(100);
    assert_eq!(host.last(), error("advance blew up"));
    assert_eq!(host.host.next_wake(), None);
    let count = host.received.borrow().len();
    host.command(SimCommand::Pause);
    host.advance(1000);
    assert_eq!(host.received.borrow().len(), count);
}

#[test]
fn a_command_that_panics_ends_the_session() {
    let mut host = Driven::new(|| {
        Ok(Faulty {
            handle: true,
            ..Faulty::new()
        })
    });
    host.command(SimCommand::Run);
    assert_eq!(host.last(), error("handle blew up"));
    assert!(host.host.ended());
}

#[test]
fn a_load_that_panics_ends_the_session() {
    let host = Driven::new(|| {
        Ok(Faulty {
            view: true,
            ..Faulty::new()
        })
    });
    assert_eq!(host.last(), error("view blew up"));
    let host = Driven::<Faulty>::new(|| panic!("{} blew up", "build"));
    assert_eq!(host.last(), error("build blew up"));
}

#[test]
fn dropping_the_handle_does_not_wait_for_a_stuck_engine() {
    let (release, stuck) = mpsc::channel();
    let (sender, received) = mpsc::channel();
    let handle = start_with(
        move || {
            Ok(Faulty {
                stuck: Some(stuck),
                ..Faulty::new()
            })
        },
        move |message| {
            let _ = sender.send(message);
        },
    );
    let timeout = Duration::from_secs(5);
    assert_eq!(received.recv_timeout(timeout), Ok(FromEngine::Ready));
    handle.send(ToEngine::Command {
        id: RequestId(1),
        command: SimCommand::Run,
    });
    thread::sleep(Duration::from_millis(20));
    let before = Instant::now();
    drop(handle);
    assert!(before.elapsed() < Duration::from_secs(1));
    release.send(()).unwrap();
    // why: the thread ends and says nothing more once it is let go.
    let rest: Vec<FromEngine> = received.iter().collect();
    assert!(
        !rest
            .iter()
            .any(|m| matches!(m, FromEngine::CommandResult { .. }))
    );
}
