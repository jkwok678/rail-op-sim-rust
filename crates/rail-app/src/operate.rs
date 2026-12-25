//! A session and its engine joined to the window.

use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::{AppContext as _, Context, Entity, Task, Window};
use rail_session::{
    engine_thread::{self, EngineLink},
    messages::{FromEngine, SessionSource},
    operate_input::{OperateClick, resolve_operate_click},
    session::{Connect, Effect, Session},
};

use crate::{map_view::MapView, settings::write_atomic};

/// What makes the sound of a new warning.
pub trait Sound {
    fn beep(&self);
}

/// For a system, or a test, with no sound.
pub struct Silent;

impl Sound for Silent {
    fn beep(&self) {}
}

/// Where an engine's messages go. It is called on the engine's thread.
pub type Reply = Box<dyn Fn(FromEngine) + Send>;

/// Starts an engine.
pub type Engines = Rc<dyn Fn(SessionSource, u32, Reply) -> Box<dyn EngineLink>>;

/// Real engines, each on a thread of its own.
pub fn engine_threads() -> Engines {
    Rc::new(|source, seed, reply| Box::new(engine_thread::start(source, seed, reply)))
}

/// An open session. Dropping it ends the engine without waiting for it.
pub struct Operation {
    pub session: Entity<Session>,
    _pump: Task<()>,
}

pub fn new_seed() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |since| {
            since.subsec_nanos() ^ u32::try_from(since.as_secs() & 0xffff_ffff).unwrap_or(1)
        })
}

/// Opens a session and hands what its engine says to it, and what it then asks
/// of the window to `perform`.
pub fn open<V: 'static>(
    source: SessionSource,
    seed: u32,
    engines: Engines,
    perform: fn(&mut V, Effect, &mut Window, &mut Context<V>),
    window: &mut Window,
    cx: &mut Context<V>,
) -> Operation {
    let (sender, mut receiver) = mpsc::unbounded::<(u64, FromEngine)>();
    // why: a restart starts another engine, and what the last one had already sent must not reach the new session.
    let current = Rc::new(Cell::new(0_u64));
    let latest = Rc::clone(&current);
    let connect: Connect = Box::new(move |source, seed| {
        let generation = latest.get() + 1;
        latest.set(generation);
        let sender = sender.clone();
        let reply: Reply = Box::new(move |message| {
            // why: a session that has ended has nobody left to tell.
            let _ = sender.unbounded_send((generation, message));
        });
        engines(source, seed, reply)
    });
    let session = cx.new(|_| Session::open(source, seed, connect));
    let weak = session.downgrade();
    let pump = cx.spawn_in(window, async move |this, cx| {
        while let Some(first) = receiver.next().await {
            let mut waiting = vec![first];
            while let Ok(next) = receiver.try_recv() {
                waiting.push(next);
            }
            let went = this.update_in(cx, |this, window, cx| {
                let effects = weak.update(cx, |session, cx| {
                    let effects: Vec<Effect> = waiting
                        .into_iter()
                        .filter(|&(generation, _)| generation == current.get())
                        .flat_map(|(_, message)| session.receive(message))
                        .collect();
                    cx.notify();
                    effects
                });
                for effect in effects.into_iter().flatten() {
                    perform(this, effect, window, cx);
                }
            });
            if went.is_err() {
                break;
            }
        }
    });
    Operation {
        session,
        _pump: pump,
    }
}

/// Shows the session on the map: its latest view and the half-made route.
pub fn feed<V: 'static>(session: &Entity<Session>, map: &Entity<MapView>, cx: &mut Context<V>) {
    let (view, marks) = {
        let session = session.read(cx);
        let marks = session
            .route_start
            .into_iter()
            .chain(session.route_via.iter().copied())
            .collect();
        (session.view.clone(), marks)
    };
    map.update(cx, |map, cx| {
        map.set_view(view, cx);
        map.set_route_marks(marks, cx);
    });
}

/// Does what a click on the map asks for.
pub fn click<V: 'static>(session: &Entity<Session>, click: &OperateClick, cx: &mut Context<V>) {
    session.update(cx, |session, cx| {
        let intent = resolve_operate_click(&session.input_state(), click);
        session.apply_operate_intent(intent);
        cx.notify();
    });
}

/// Asks where to put a performance log and writes it there. `failed` is told why
/// it could not be; a cancelled dialog is not a failure.
pub fn save_log<V: 'static>(
    file_name: String,
    text: String,
    failed: fn(&mut V, String, &mut Context<V>),
    window: &mut Window,
    cx: &mut Context<V>,
) -> Task<()> {
    let folder = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let chosen = cx.prompt_for_new_path(&folder, Some(&file_name));
    cx.spawn_in(window, async move |this, cx| {
        let written = match chosen.await {
            Ok(Ok(Some(path))) => {
                cx.background_spawn(async move {
                    write_atomic(&path, text.as_bytes()).map_err(|error| error.to_string())
                })
                .await
            }
            Ok(Err(error)) => Err(error.to_string()),
            Ok(Ok(None)) | Err(_) => Ok(()),
        };
        if let Err(error) = written {
            let message = format!("The performance log could not be saved. {error}");
            // why: this fails only once the window has gone.
            let _ = this.update(cx, |this, cx| failed(this, message, cx));
        }
    })
}
