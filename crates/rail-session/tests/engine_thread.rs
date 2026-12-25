//! A session on a real engine thread, from opening a railway to resuming it.

// why: clippy lets only code under `cfg(test)` unwrap, helpers included.
#[cfg(test)]
mod session {
    use std::sync::Arc;
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::{Duration, Instant};

    use rail_core::map::RailMap;
    use rail_core::timetable::{Cell, Timetable};
    use rail_session::engine_thread::start;
    use rail_session::messages::{FromEngine, SessionSource};
    use rail_session::session::{Session, SessionStatus};
    use rail_sim::types::{RouteKind, RunState, SimCommand};

    const RAILWAY: &str = include_str!("../../../scenarios/passing-loop/railway.yaml");
    const TIMETABLE: &str = include_str!("../../../scenarios/passing-loop/timetable.yaml");
    const WAIT: Duration = Duration::from_secs(10);

    struct Running {
        session: Session,
        engines: Receiver<Receiver<FromEngine>>,
        messages: Receiver<FromEngine>,
    }

    impl Running {
        fn open(source: SessionSource) -> Self {
            let (hand_over, engines) = mpsc::channel();
            let session = Session::open(
                source,
                1,
                Box::new(move |source, seed| {
                    let (sender, messages) = mpsc::channel();
                    hand_over.send(messages).unwrap();
                    Box::new(start(source, seed, move |message| {
                        let _ = sender.send(message);
                    }))
                }),
            );
            let messages = engines.recv().unwrap();
            Self {
                session,
                engines,
                messages,
            }
        }

        /// Takes messages in until the session is as wanted.
        fn until(&mut self, wanted: impl Fn(&Session) -> bool) {
            let deadline = Instant::now() + WAIT;
            while !wanted(&self.session) {
                let left = deadline.saturating_duration_since(Instant::now());
                let message = match self.messages.recv_timeout(left) {
                    Ok(message) => message,
                    Err(error) => panic!("{error}: {:?}", self.session.notice),
                };
                self.session.receive(message);
            }
        }

        fn take_for(&mut self, time: Duration) {
            let deadline = Instant::now() + time;
            while let Ok(message) = self
                .messages
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                self.session.receive(message);
            }
        }
    }

    fn source() -> SessionSource {
        SessionSource {
            map: Arc::new(RailMap::from_yaml(RAILWAY).unwrap()),
            timetable: Arc::new(Timetable::from_yaml(TIMETABLE).unwrap()),
            snapshot: None,
        }
    }

    #[test]
    fn plays_a_session_and_resumes_it() {
        let mut running = Running::open(source());
        running.until(|s| s.view.is_some());
        assert_eq!(running.session.status, SessionStatus::Ready);

        running
            .session
            .sim_command(SimCommand::SetSpeed { speed: 16.0 });
        running.session.run_or_pause();
        thread::sleep(Duration::from_millis(1500));
        running.take_for(Duration::from_millis(200));
        let view = running.session.view.clone().unwrap();
        assert_eq!(view.run, RunState::Running);
        assert!(view.time > 28_800.0 + 15.0, "{}", view.time);
        assert!(!view.trains.is_empty());
        assert!(!running.session.timetables.is_empty());

        running.session.sim_command(SimCommand::SetRoute {
            from: Cell { gx: 4, gy: 0 },
            to: Cell { gx: 14, gy: 1 },
            kind: RouteKind::Preferred,
            via: Vec::new(),
        });
        running.until(|s| {
            s.view
                .as_ref()
                .is_some_and(|v| !v.routes.is_empty() || v.pending_route.is_some())
        });
        assert_eq!(running.session.notice, None);

        running.session.run_or_pause();
        running.until(|s| s.view.as_ref().is_some_and(|v| v.run == RunState::Paused));

        let at = rail_session::file_stamp::FileTime {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        };
        running.session.save_performance_log(at);
        let deadline = Instant::now() + WAIT;
        let saved = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = running.messages.recv_timeout(left).expect("no log");
            if let Some(effect) = running.session.receive(message).pop() {
                break effect;
            }
        };
        assert!(matches!(
            saved,
            rail_session::session::Effect::SaveLog { text, .. } if text.contains("1T01")
        ));

        let time = running.session.view.as_ref().unwrap().time;
        let id = running.session.refresh_snapshot().unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = running.messages.recv_timeout(left).expect("no snapshot");
            let effects = running.session.receive(message);
            if effects.contains(&rail_session::session::Effect::SnapshotReady(id)) {
                break;
            }
        }
        let snapshot = running.session.snapshot.clone().unwrap();
        assert_eq!(snapshot.state.time, time);
        let lines = snapshot.log.len();

        let mut resumed = Running::open(SessionSource {
            snapshot: Some(snapshot),
            ..source()
        });
        resumed.until(|s| s.view.is_some() && s.log.len() >= lines);
        let view = resumed.session.view.clone().unwrap();
        assert_eq!(view.run, RunState::Paused);
        assert_eq!(view.time, time);
        assert!(resumed.session.warnings.is_empty());

        resumed.session.restart();
        resumed.messages = resumed.engines.recv().unwrap();
        resumed.until(|s| s.view.is_some());
        assert_eq!(
            resumed.session.view.as_ref().unwrap().run,
            RunState::Prestart
        );
    }
}
