//! The thread one engine runs on: messages in, views, log lines and snapshots out.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use rail_sim::engine::{Engine, EngineOptions};
use rail_sim::snapshot::EngineSnapshot;
use rail_sim::types::{CommandResult, LogLine, RunState, SimCommand, TrainId, TrainTimetableRow};
use rail_sim::view_types::SimView;

use crate::messages::{FromEngine, SessionSource, ToEngine};

const FRAME: Duration = Duration::from_millis(16);
/// why: 10 Hz is enough for a signalling panel, and publishing every frame would flood the host.
const VIEW: Duration = Duration::from_millis(100);
/// why: a stalled thread must not lurch the clock forward by the whole gap.
const MAX_FRAME_S: f64 = 0.25;
/// why: often enough that a reload loses only seconds, rarely enough that saving does not cost frames.
const SNAPSHOT: Duration = Duration::from_secs(5);

/// Where a session's messages to its engine go.
pub trait EngineLink {
    fn send(&self, message: ToEngine);
}

/// One engine's thread. Dropping it ends the thread without waiting for it.
pub struct EngineHandle {
    sender: Sender<ToEngine>,
    closed: Arc<AtomicBool>,
}

impl EngineHandle {
    pub fn send(&self, message: ToEngine) {
        // why: a thread that has ended has already said why, so there is no one left to tell.
        let _ = self.sender.send(message);
    }
}

impl EngineLink for EngineHandle {
    fn send(&self, message: ToEngine) {
        EngineHandle::send(self, message);
    }
}

impl Drop for EngineHandle {
    /// why: never joins, as an engine stuck in a step would take the window with it.
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

/// Starts an engine on its own thread. `send` is called on that thread.
pub fn start(
    source: SessionSource,
    seed: u32,
    send: impl Fn(FromEngine) + Send + 'static,
) -> EngineHandle {
    start_with(move || build(&source, seed), send)
}

fn build(source: &SessionSource, seed: u32) -> Result<Engine, String> {
    let mut options = EngineOptions::new(&source.map, (*source.timetable).clone());
    options.snapshot = source.snapshot.as_deref().cloned();
    options.seed = seed;
    Engine::new(options).map_err(|error| error.to_string())
}

fn start_with<E: Sim>(
    make: impl FnOnce() -> Result<E, String> + Send + 'static,
    send: impl Fn(FromEngine) + Send + 'static,
) -> EngineHandle {
    let (sender, receiver) = mpsc::channel();
    let closed = Arc::new(AtomicBool::new(false));
    // why: handed over after the thread has started, so `send` is still here to report one that does not.
    let (hand_over, handed) = mpsc::sync_channel(1);
    let thread_closed = Arc::clone(&closed);
    let spawned = thread::Builder::new()
        .name("engine".to_owned())
        .spawn(move || {
            if let Ok((make, send)) = handed.recv() {
                run(make, send, &receiver, &thread_closed);
            }
        });
    match spawned {
        Ok(_) => {
            // why: the thread is waiting for this, so it cannot fail.
            let _ = hand_over.send((make, send));
        }
        Err(error) => send(FromEngine::Error(format!(
            "The simulation worker could not start: {error}"
        ))),
    }
    EngineHandle { sender, closed }
}

fn run<E: Sim>(
    make: impl FnOnce() -> Result<E, String>,
    send: impl Fn(FromEngine),
    receiver: &Receiver<ToEngine>,
    closed: &AtomicBool,
) {
    let epoch = Instant::now();
    let is_closed = || closed.load(Ordering::Acquire);
    let mut host = Host::new(|message| {
        if !is_closed() {
            send(message);
        }
    });
    host.load(epoch.elapsed(), make);
    while !is_closed() && !host.ended() {
        let message = match host.next_wake() {
            Some(at) => match receiver.recv_timeout(at.saturating_sub(epoch.elapsed())) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match receiver.recv() {
                Ok(message) => Some(message),
                Err(_) => break,
            },
        };
        if is_closed() {
            break;
        }
        if let Some(message) = message {
            host.receive(epoch.elapsed(), message);
        }
        // why: checked after a message too, so a stream of them cannot hold the clock back.
        if host.next_wake().is_some_and(|at| at <= epoch.elapsed()) {
            host.frame(epoch.elapsed());
        }
    }
}

/// What the host asks of an engine, so a test can give it one that fails.
trait Sim: 'static {
    fn handle(&mut self, command: SimCommand) -> CommandResult;
    /// `seconds` is wall time, which the engine's own speed turns into timetable time.
    fn advance(&mut self, seconds: f64);
    /// Whether time passing changes anything.
    fn ticking(&self) -> bool;
    fn version(&self) -> u64;
    fn view(&self) -> SimView;
    fn drain_log(&mut self) -> Vec<LogLine>;
    fn drain_timetables(&mut self) -> IndexMap<TrainId, Vec<TrainTimetableRow>>;
    fn snapshot(&self) -> EngineSnapshot;
    fn full_log(&self) -> (Vec<LogLine>, bool);
}

impl Sim for Engine {
    fn handle(&mut self, command: SimCommand) -> CommandResult {
        Engine::handle(self, command)
    }

    fn advance(&mut self, seconds: f64) {
        let speed = self.state().speed;
        Engine::advance(self, seconds * speed);
    }

    fn ticking(&self) -> bool {
        self.state().run == RunState::Running && self.state().messages.is_empty()
    }

    fn version(&self) -> u64 {
        Engine::version(self)
    }

    fn view(&self) -> SimView {
        Engine::view(self)
    }

    fn drain_log(&mut self) -> Vec<LogLine> {
        Engine::drain_log(self)
    }

    fn drain_timetables(&mut self) -> IndexMap<TrainId, Vec<TrainTimetableRow>> {
        Engine::drain_timetables(self)
    }

    fn snapshot(&self) -> EngineSnapshot {
        Engine::snapshot(self)
    }

    fn full_log(&self) -> (Vec<LogLine>, bool) {
        let log = Engine::full_log(self);
        (log.lines.to_vec(), log.cut)
    }
}

/// The loop's rules, driven by times it is given. `now` counts from when the host was made.
struct Host<E, F> {
    /// why: `None` before a load and after a failure.
    engine: Option<E>,
    send: F,
    last: Duration,
    last_view: Duration,
    last_version: u64,
    last_snapshot: Duration,
    last_snapshot_version: Option<u64>,
    frame_at: Duration,
}

impl<E: Sim, F: Fn(FromEngine)> Host<E, F> {
    fn new(send: F) -> Self {
        Self {
            engine: None,
            send,
            last: Duration::ZERO,
            last_view: Duration::ZERO,
            last_version: 0,
            last_snapshot: Duration::ZERO,
            last_snapshot_version: None,
            frame_at: Duration::ZERO,
        }
    }

    fn ended(&self) -> bool {
        self.engine.is_none()
    }

    fn load(&mut self, now: Duration, make: impl FnOnce() -> Result<E, String>) {
        self.guard(|host| match make() {
            Ok(engine) => {
                host.last_version = engine.version();
                host.last_snapshot_version = None;
                host.engine = Some(engine);
                (host.send)(FromEngine::Ready);
                host.publish(now, true);
                host.last = now;
                host.frame_at = now + FRAME;
            }
            Err(message) => host.fail(message),
        });
    }

    fn receive(&mut self, now: Duration, message: ToEngine) {
        // why: the loop sleeps while time changes nothing, and that sleep must not count once the clock runs again.
        if !self.engine.as_ref().is_some_and(Sim::ticking) {
            self.last = now;
            self.frame_at = now + FRAME;
        }
        self.guard(|host| {
            let Some(engine) = host.engine.as_mut() else {
                return;
            };
            match message {
                ToEngine::Command { id, command } => {
                    let result = engine.handle(command);
                    (host.send)(FromEngine::CommandResult { id, result });
                    host.publish(now, false);
                    host.publish_snapshot(now, true);
                }
                ToEngine::RequestSnapshot { id } => {
                    host.publish_snapshot(now, true);
                    let result = CommandResult::done();
                    (host.send)(FromEngine::CommandResult { id, result });
                }
                ToEngine::RequestLog { id } => {
                    let (lines, cut) = engine.full_log();
                    (host.send)(FromEngine::FullLog { id, lines, cut });
                }
            }
        });
    }

    fn frame(&mut self, now: Duration) {
        self.guard(|host| {
            let Some(engine) = host.engine.as_mut() else {
                return;
            };
            let seconds = now.saturating_sub(host.last).as_secs_f64().min(MAX_FRAME_S);
            host.last = now;
            engine.advance(seconds);
            if now.saturating_sub(host.last_view) >= VIEW {
                host.publish(now, false);
            }
            host.publish_snapshot(now, false);
            host.frame_at = now + FRAME;
        });
    }

    /// When the next frame is wanted, or `None` when only a message can change anything.
    fn next_wake(&self) -> Option<Duration> {
        let engine = self.engine.as_ref()?;
        if engine.ticking() || engine.version() != self.last_version {
            Some(self.frame_at)
        } else if Some(engine.version()) != self.last_snapshot_version {
            Some(self.frame_at.max(self.last_snapshot + SNAPSHOT))
        } else {
            None
        }
    }

    /// why: `force` follows a command, so a signaller's action is saved without waiting for the next tick.
    fn publish_snapshot(&mut self, now: Duration, force: bool) {
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        if Some(engine.version()) == self.last_snapshot_version {
            return;
        }
        if !force && now.saturating_sub(self.last_snapshot) < SNAPSHOT {
            return;
        }
        self.last_snapshot = now;
        self.last_snapshot_version = Some(engine.version());
        (self.send)(FromEngine::Snapshot(Arc::new(engine.snapshot())));
    }

    /// why: timetables go ahead of the view, so its trains already have their rows.
    fn publish(&mut self, now: Duration, first: bool) {
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        let rows = engine.drain_timetables();
        if !rows.is_empty() {
            (self.send)(FromEngine::Timetables(rows));
        }
        self.last_view = now;
        if first || engine.version() != self.last_version {
            self.last_version = engine.version();
            (self.send)(FromEngine::View(Arc::new(engine.view())));
        }
        let lines = engine.drain_log();
        if !lines.is_empty() {
            (self.send)(FromEngine::Log(lines));
        }
    }

    /// why: a panic may have left the engine half-advanced, so its state cannot
    /// be trusted and the session ends.
    fn guard(&mut self, work: impl FnOnce(&mut Self)) {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| work(self))) {
            self.fail(panic_message(panic.as_ref()));
        }
    }

    fn fail(&mut self, message: String) {
        self.engine = None;
        (self.send)(FromEngine::Error(message));
    }
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    if let Some(text) = panic.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = panic.downcast_ref::<String>() {
        text.clone()
    } else {
        "The simulation stopped unexpectedly.".to_owned()
    }
}

#[cfg(test)]
mod tests;
