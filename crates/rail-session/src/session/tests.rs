use std::cell::RefCell;

use rail_core::map::RailMap;
use rail_core::timetable::Timetable;
use rail_sim::clock::SpeedStep;
use rail_sim::engine::{Engine, EngineOptions};
use rail_sim::types::{LogLevel, SimMessage, TrainId};
use rail_sim::view_types::TrainView;

use super::*;
use crate::file_stamp::FileTime;
use crate::operate_input::OperateIntent;
use crate::test_fixtures::{sim_view, train_view};

const AT: Cell = Cell { gx: 2, gy: 0 };
const TO: Cell = Cell { gx: 6, gy: 0 };
const NOW: FileTime = FileTime {
    year: 2026,
    month: 12,
    day: 25,
    hour: 9,
    minute: 8,
    second: 7,
};

/// What was sent, and what each engine was started with.
#[derive(Default)]
struct Wire {
    sent: Vec<ToEngine>,
    opened: Vec<(Option<Arc<EngineSnapshot>>, u32)>,
}

struct FakeLink(Rc<RefCell<Wire>>);

impl EngineLink for FakeLink {
    fn send(&self, message: ToEngine) {
        self.0.borrow_mut().sent.push(message);
    }
}

fn source(snapshot: Option<EngineSnapshot>) -> SessionSource {
    let timetable = "version: 1\ntitle: Peak\nstartTime: 21600\nservices: []\n";
    SessionSource {
        map: Arc::new(RailMap::new()),
        timetable: Arc::new(Timetable::from_yaml(timetable).unwrap()),
        snapshot: snapshot.map(Arc::new),
    }
}

fn snapshot(log: Vec<LogLine>) -> EngineSnapshot {
    let source = source(None);
    let timetable = (*source.timetable).clone();
    let engine = Engine::new(EngineOptions::new(&source.map, timetable)).unwrap();
    EngineSnapshot {
        log,
        ..engine.snapshot()
    }
}

struct Fake {
    session: Session,
    wire: Rc<RefCell<Wire>>,
    /// How many of the commands sent have been answered.
    answered: usize,
}

impl std::ops::Deref for Fake {
    type Target = Session;

    fn deref(&self) -> &Session {
        &self.session
    }
}

impl std::ops::DerefMut for Fake {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.session
    }
}

fn open_with(snapshot: Option<EngineSnapshot>) -> Fake {
    let wire = Rc::new(RefCell::new(Wire::default()));
    let opened = Rc::clone(&wire);
    let session = Session::open(
        source(snapshot),
        7,
        Box::new(move |source, seed| {
            opened.borrow_mut().opened.push((source.snapshot, seed));
            Box::new(FakeLink(Rc::clone(&opened)))
        }),
    );
    Fake {
        session,
        wire,
        answered: 0,
    }
}

fn open() -> Fake {
    open_with(None)
}

impl Fake {
    fn commands(&self) -> Vec<SimCommand> {
        let wire = self.wire.borrow();
        wire.sent
            .iter()
            .filter_map(|m| match m {
                ToEngine::Command { command, .. } => Some(command.clone()),
                _ => None,
            })
            .collect()
    }

    fn take_commands(&mut self) -> Vec<SimCommand> {
        let commands = self.commands();
        self.wire.borrow_mut().sent.clear();
        self.answered = 0;
        commands
    }

    fn last_id(&self) -> RequestId {
        match self.wire.borrow().sent.last().unwrap() {
            ToEngine::Command { id, .. }
            | ToEngine::RequestSnapshot { id }
            | ToEngine::RequestLog { id } => *id,
        }
    }

    /// Answers every command not yet answered.
    fn answer(&mut self, result: CommandResult) {
        loop {
            let ids: Vec<RequestId> = self
                .wire
                .borrow()
                .sent
                .iter()
                .skip(self.answered)
                .filter_map(|m| match m {
                    ToEngine::Command { id, .. } => Some(*id),
                    _ => None,
                })
                .collect();
            if ids.is_empty() {
                return;
            }
            self.answered = self.wire.borrow().sent.len();
            for id in ids {
                let result = result.clone();
                self.session
                    .receive(FromEngine::CommandResult { id, result });
            }
        }
    }

    fn accept(&mut self) {
        self.answer(CommandResult::done());
    }

    fn show(&mut self, view: SimView) {
        self.session.receive(FromEngine::View(Arc::new(view)));
    }
}

fn view(run: RunState) -> SimView {
    SimView { run, ..sim_view() }
}

fn refused() -> CommandResult {
    CommandResult::refused("no")
}

fn lockable() -> CommandResult {
    CommandResult {
        can_lock: true,
        ..refused()
    }
}

fn plain(text: &str) -> LogLine {
    LogLine {
        time: 1.0,
        level: LogLevel::Info,
        text: text.to_owned(),
        screen: None,
    }
}

fn shown(text: &str) -> LogLine {
    LogLine {
        screen: Some(format!("00:00:01: {text}")),
        level: LogLevel::Warning,
        ..plain(&format!("00:00:01 WARNING: {text}"))
    }
}

fn warning_texts(session: &Session) -> Vec<&str> {
    session.warnings.iter().map(|w| w.text.as_str()).collect()
}

#[test]
fn waits_for_the_engine() {
    let session = open();
    assert_eq!(session.status, SessionStatus::Loading);
    assert_eq!(session.wire.borrow().opened, vec![(None, 7)]);
    assert!(session.view.is_none());
    assert!(session.show_log && session.show_actions_due && !session.show_summary);
}

#[test]
fn lands_views_log_lines_readiness_and_snapshots() {
    let mut session = open();
    assert!(session.receive(FromEngine::Ready).is_empty());
    session.show(view(RunState::Running));
    let log = FromEngine::Log(vec![plain("hello")]);
    assert!(session.receive(log).is_empty());
    let snap = Arc::new(snapshot(Vec::new()));
    session.receive(FromEngine::Snapshot(Arc::clone(&snap)));
    assert_eq!(session.status, SessionStatus::Ready);
    assert_eq!(session.view.as_ref().unwrap().run, RunState::Running);
    assert_eq!(session.log.len(), 1);
    assert_eq!(session.snapshot.as_ref(), Some(&snap));
}

#[test]
fn a_train_that_has_left_takes_its_menu_dialog_and_rows() {
    let mut session = open();
    let with_train = SimView {
        trains: vec![train_view()],
        ..sim_view()
    };
    let rows = IndexMap::from([(TrainId(1), Vec::new())]);
    session.receive(FromEngine::Timetables(rows));
    session.show(with_train.clone());
    session.open_train_menu(TrainId(1), 0.0, 0.0);
    session.train_dialog = Some(TrainDialogState {
        kind: TrainDialogKind::RemoveTrain,
        train_id: TrainId(1),
    });
    session.show(with_train.clone());
    assert!(session.train_menu.is_some() && session.train_dialog.is_some());
    assert_eq!(session.timetables.len(), 1);
    session.show(sim_view());
    assert!(session.train_menu.is_none() && session.train_dialog.is_none());
    assert!(session.timetables.is_empty());
}

#[test]
fn a_message_takes_the_menu_away_and_counts_as_a_dialog() {
    let mut session = open();
    let train: TrainView = train_view();
    let mut shown = SimView {
        trains: vec![train],
        ..sim_view()
    };
    session.show(shown.clone());
    session.open_train_menu(TrainId(1), 1.0, 2.0);
    assert!(!session.operate_dialog_open());
    shown.message = Some(SimMessage {
        id: 1,
        text: "boo".to_owned(),
    });
    session.show(shown);
    assert!(session.train_menu.is_none());
    assert!(session.operate_dialog_open());
}

#[test]
fn an_engine_error_ends_the_session_and_settles_what_was_waiting() {
    let mut session = open();
    let snap = Arc::new(snapshot(Vec::new()));
    session.receive(FromEngine::Snapshot(Arc::clone(&snap)));
    session.run_or_pause();
    let effects = session.receive(FromEngine::Error("boom".to_owned()));
    assert!(effects.is_empty());
    assert_eq!(session.status, SessionStatus::Error);
    assert_eq!(session.error.as_deref(), Some("boom"));
    assert_eq!(session.notice.as_deref(), Some("boom"));
    assert_eq!(session.snapshot.as_ref(), Some(&snap));
    // nothing more is sent, and later commands are refused at once
    session.take_commands();
    session.notice = None;
    session.jump_clock(5.0);
    assert!(session.commands().is_empty());
    assert_eq!(session.notice.as_deref(), Some("boom"));
    assert_eq!(session.refresh_snapshot(), None);
}

#[test]
fn restart_starts_the_timetable_over_on_a_new_engine() {
    let mut session = open_with(Some(snapshot(vec![plain("old")])));
    session.receive(FromEngine::Error("dead".to_owned()));
    session.restart();
    assert_eq!(session.status, SessionStatus::Loading);
    assert_eq!(session.error, None);
    assert!(session.snapshot.is_none());
    let opened = session.wire.borrow().opened.clone();
    assert_eq!(opened.len(), 2);
    assert!(opened[1].0.is_none());
    assert_ne!(opened[0].1, opened[1].1);
    session.run_or_pause();
    assert_eq!(session.commands(), [SimCommand::Run]);
}

#[test]
fn a_resumed_session_replays_its_log_quietly() {
    let saved = vec![shown("old"), plain("older")];
    let mut session = open_with(Some(snapshot(saved.clone())));
    assert!(session.snapshot.is_some());
    assert!(
        session
            .receive(FromEngine::Log(vec![saved[0].clone()]))
            .is_empty()
    );
    let effects = session.receive(FromEngine::Log(vec![saved[1].clone(), shown("new")]));
    assert_eq!(effects, [Effect::Beep]);
    assert_eq!(warning_texts(&session), ["00:00:01: new"]);
    assert_eq!(session.log.len(), 3);
    assert_eq!(
        session.log.iter().map(|l| l.seq).collect::<Vec<_>>(),
        [1, 2, 3]
    );
}

#[test]
fn keeps_the_newest_ten_warnings_and_does_not_bring_one_back() {
    let mut session = open();
    let mut lines = vec![plain("a")];
    lines.extend((0..12).map(|i| shown(&format!("w{i}"))));
    assert_eq!(session.receive(FromEngine::Log(lines)), [Effect::Beep]);
    let texts = warning_texts(&session);
    assert_eq!(texts.len(), 10);
    assert_eq!(texts.first(), Some(&"00:00:01: w2"));
    assert_eq!(texts.last(), Some(&"00:00:01: w11"));
    let seq = session.warnings.last().unwrap().seq;
    session.remove_warning(seq);
    assert_eq!(session.warnings.len(), 9);
    assert!(
        session
            .receive(FromEngine::Log(vec![plain("b")]))
            .is_empty()
    );
    assert_eq!(session.warnings.len(), 9);
}

#[test]
fn keeps_only_the_latest_lines_of_the_log() {
    let mut session = open();
    session.receive(FromEngine::Log(vec![plain("x"); LOG_LIMIT + 5]));
    assert_eq!(session.log.len(), LOG_LIMIT);
    assert_eq!(session.log[0].seq, 6);
}

#[test]
fn the_reply_becomes_the_notice_unless_a_message_box_says_it() {
    let mut session = open();
    session.sim_command(SimCommand::Run);
    session.answer(refused());
    assert_eq!(session.notice.as_deref(), Some("no"));
    session.sim_command(SimCommand::Run);
    session.answer(CommandResult {
        announced: true,
        ..refused()
    });
    assert_eq!(session.notice, None);
    session.set_notice(Some("before".to_owned()));
    session.quiet_sim_command(SimCommand::Run);
    session.answer(refused());
    assert_eq!(session.notice.as_deref(), Some("before"));
}

#[test]
fn runs_a_stopped_clock_and_pauses_a_running_one() {
    let mut session = open();
    session.show(view(RunState::Prestart));
    session.run_or_pause();
    session.show(view(RunState::Running));
    session.run_or_pause();
    assert_eq!(session.commands(), [SimCommand::Run, SimCommand::Pause]);
}

#[test]
fn steps_the_speed_from_the_one_shown() {
    let mut session = open();
    session.show(SimView {
        speed: 4.0,
        ..sim_view()
    });
    session.change_speed(SpeedStep::Slower);
    assert_eq!(session.commands(), [SimCommand::SetSpeed { speed: 2.0 }]);
}

#[test]
fn arms_and_disarms_cancelling_and_calling_on() {
    let mut session = open();
    session.route_start = Some(AT);
    session.toggle_route_cancel();
    assert!(session.cancel_armed && session.route_start.is_none());
    session.toggle_route_cancel();
    assert!(!session.cancel_armed);
    session.toggle_call_on();
    assert!(!session.call_on_armed, "no train may be called on");
    let train = TrainView {
        calling_on_allowed: true,
        ..train_view()
    };
    session.show(SimView {
        trains: vec![train],
        ..sim_view()
    });
    session.toggle_call_on();
    assert!(session.call_on_armed);
    session.show(sim_view());
    assert!(!session.call_on_armed);
}

#[test]
fn a_hover_over_warnings_holds_a_running_clock() {
    let mut session = open();
    session.show(view(RunState::Running));
    session.hold_clock_for_warnings(true);
    session.show(view(RunState::Paused));
    session.take_commands();
    session.run_or_pause();
    assert_eq!(session.commands(), [SimCommand::Run]);
    assert!(!session.clock_held_by_warnings);
    session.hold_clock_for_warnings(false);
    assert_eq!(session.commands(), [SimCommand::Run]);
}

#[test]
fn run_or_pause_before_the_hover_pause_shows_still_clears_the_hold() {
    let mut session = open();
    session.show(view(RunState::Running));
    session.hold_clock_for_warnings(true);
    session.take_commands();
    session.run_or_pause();
    session.hold_clock_for_warnings(false);
    assert_eq!(session.commands(), [SimCommand::Pause]);
}

#[test]
fn run_or_pause_clears_a_resume_still_on_its_way() {
    let mut session = open();
    session.show(view(RunState::Running));
    session.hold_clock_for_warnings(true);
    session.show(view(RunState::Paused));
    session.hold_clock_for_warnings(false);
    assert_eq!(session.warning_resume, WarningResume::Sent);
    session.take_commands();
    session.run_or_pause();
    assert_eq!(session.warning_resume, WarningResume::None);
    session.hold_clock_for_warnings(true);
    assert_eq!(session.commands(), [SimCommand::Run]);
}

#[test]
fn a_quick_return_pauses_again_until_the_view_says_running() {
    let mut session = open();
    session.show(view(RunState::Running));
    session.hold_clock_for_warnings(true);
    session.show(view(RunState::Paused));
    session.hold_clock_for_warnings(false);
    session.accept();
    assert_eq!(session.warning_resume, WarningResume::Acked);
    session.hold_clock_for_warnings(true);
    assert_eq!(
        session.commands(),
        [SimCommand::Pause, SimCommand::Run, SimCommand::Pause]
    );
    assert!(session.clock_held_by_warnings);
    session.hold_clock_for_warnings(false);
    session.accept();
    session.show(view(RunState::Running));
    assert_eq!(session.warning_resume, WarningResume::None);
}

#[test]
fn an_older_running_view_does_not_clear_an_unanswered_resume() {
    let mut session = open();
    session.show(view(RunState::Running));
    session.hold_clock_for_warnings(true);
    session.hold_clock_for_warnings(false);
    session.show(view(RunState::Running));
    assert_eq!(session.warning_resume, WarningResume::Sent);
    session.show(view(RunState::Paused));
    session.take_commands();
    session.hold_clock_for_warnings(true);
    assert_eq!(session.commands(), [SimCommand::Pause]);
}

#[test]
fn a_refused_resume_is_forgotten() {
    let mut session = open();
    session.show(view(RunState::Running));
    session.hold_clock_for_warnings(true);
    session.show(view(RunState::Paused));
    session.hold_clock_for_warnings(false);
    session.answer(refused());
    assert_eq!(session.warning_resume, WarningResume::None);
    session.take_commands();
    session.hold_clock_for_warnings(true);
    assert!(session.commands().is_empty());
}

#[test]
fn remembers_a_route_start_the_engine_accepts() {
    let mut session = open();
    let start = OperateIntent::StartRoute {
        at: AT,
        kind: RouteKind::Auto,
    };
    session.apply_operate_intent(start.clone());
    session.answer(refused());
    assert_eq!(session.route_start, None);
    session.apply_operate_intent(start);
    session.accept();
    assert_eq!(session.route_start, Some(AT));
    let checked = SimCommand::CheckRouteStart {
        at: AT,
        kind: RouteKind::Auto,
    };
    assert_eq!(session.commands(), [checked.clone(), checked]);
}

#[test]
fn a_refused_finish_keeps_the_start_and_via_points() {
    let mut session = open();
    let via = vec![Cell { gx: 9, gy: 9 }];
    session.route_start = Some(AT);
    session.route_via.clone_from(&via);
    let finish = OperateIntent::FinishRoute {
        from: AT,
        to: TO,
        via: via.clone(),
        kind: RouteKind::Preferred,
    };
    session.apply_operate_intent(finish.clone());
    session.answer(refused());
    assert_eq!(session.route_start, Some(AT));
    assert_eq!(session.route_via, via);
    session.apply_operate_intent(finish);
    session.accept();
    assert_eq!(session.route_start, None);
    assert!(session.route_via.is_empty());
}

#[test]
fn setting_every_auto_route_drops_a_half_made_one() {
    let mut session = open();
    session.route_start = Some(AT);
    session.set_all_auto_routes();
    session.answer(refused());
    assert_eq!(session.route_start, Some(AT));
    session.set_all_auto_routes();
    session.accept();
    assert_eq!(session.route_start, None);
}

#[test]
fn pins_and_abandons_without_asking_the_engine() {
    let mut session = open();
    session.route_start = Some(AT);
    session.apply_operate_intent(OperateIntent::AddVia { at: TO });
    session.apply_operate_intent(OperateIntent::AddVia { at: AT });
    assert_eq!(session.route_via, [TO, AT]);
    assert_eq!(session.input_state().route_via, [TO, AT]);
    session.set_notice(Some("old".to_owned()));
    session.apply_operate_intent(OperateIntent::AbandonRoute);
    assert_eq!(session.route_start, None);
    assert_eq!(session.notice, None);
    assert!(session.commands().is_empty());
}

#[test]
fn sends_clicks_on_the_railway() {
    let mut session = open();
    session.call_on_armed = true;
    for intent in [
        OperateIntent::CancelRoute { at: AT },
        OperateIntent::TogglePoints { at: AT },
        OperateIntent::ToggleCrossing { at: AT },
        OperateIntent::CallOn { at: AT },
        OperateIntent::None,
    ] {
        session.apply_operate_intent(intent);
    }
    assert!(!session.call_on_armed);
    assert_eq!(
        session.commands(),
        [
            SimCommand::CancelRoute {
                at: AT,
                lock: false
            },
            SimCommand::TogglePoints { at: AT },
            SimCommand::ToggleCrossing { at: AT },
            SimCommand::CallOn { at: AT },
        ]
    );
}

#[test]
fn opens_and_closes_the_train_menu_without_the_engine() {
    let mut session = open();
    session.apply_operate_intent(OperateIntent::OpenTrainMenu {
        train_id: TrainId(5),
        screen_x: 80.0,
        screen_y: 160.0,
    });
    assert_eq!(
        session.train_menu,
        Some(TrainMenuState {
            train_id: TrainId(5),
            screen_x: 80.0,
            screen_y: 160.0,
        })
    );
    session.apply_operate_intent(OperateIntent::None);
    assert_eq!(session.train_menu, None);
    assert!(session.commands().is_empty());
}

fn cancel_refused(run: RunState, result: CommandResult) -> Fake {
    let mut session = open();
    session.show(view(run));
    session.cancel_armed = true;
    session.apply_operate_intent(OperateIntent::CancelRoute { at: AT });
    session.answer(result);
    session
}

#[test]
fn offers_a_lock_only_when_one_would_work() {
    for result in [CommandResult::done(), refused()] {
        assert_eq!(cancel_refused(RunState::Paused, result).lock_prompt, None);
    }
    let session = cancel_refused(RunState::Paused, lockable());
    let prompt = LockPrompt {
        at: AT,
        clock_was_running: false,
    };
    assert_eq!(session.lock_prompt, Some(prompt));
    assert!(session.operate_dialog_open());
}

#[test]
fn locking_sends_the_cancel_again_and_closes() {
    let mut session = cancel_refused(RunState::Paused, lockable());
    session.take_commands();
    session.lock_route();
    assert_eq!(
        session.commands(),
        [SimCommand::CancelRoute { at: AT, lock: true }]
    );
    assert_eq!(session.lock_prompt, None);
    assert!(session.cancel_armed);
}

#[test]
fn keeping_the_route_sends_nothing() {
    let mut session = cancel_refused(RunState::Paused, lockable());
    session.take_commands();
    session.keep_route();
    session.lock_route();
    assert!(session.commands().is_empty());
    assert_eq!(session.lock_prompt, None);
}

#[test]
fn the_clock_stops_while_it_asks_and_runs_on_after_the_lock() {
    let mut session = cancel_refused(RunState::Running, lockable());
    assert_eq!(
        session.take_commands(),
        [
            SimCommand::CancelRoute {
                at: AT,
                lock: false
            },
            SimCommand::Pause
        ]
    );
    session.set_notice(None);
    session.lock_route();
    assert_eq!(
        session.commands(),
        [
            SimCommand::CancelRoute { at: AT, lock: true },
            SimCommand::Run
        ]
    );
}

#[test]
fn keeping_the_route_runs_the_clock_on_once() {
    let mut session = cancel_refused(RunState::Running, lockable());
    session.take_commands();
    session.keep_route();
    session.keep_route();
    assert_eq!(session.commands(), [SimCommand::Run]);
}

#[test]
fn a_restart_forgets_the_question_and_does_not_start_the_new_clock() {
    let mut session = cancel_refused(RunState::Running, lockable());
    session.restart();
    session.take_commands();
    session.keep_route();
    session.lock_route();
    assert!(session.commands().is_empty());
}

#[test]
fn saves_the_whole_log_then_the_summary() {
    let mut session = open();
    session.show(view(RunState::Running));
    session.save_performance_log(NOW);
    let id = session.last_id();
    let effects = session.receive(FromEngine::FullLog {
        id,
        lines: vec![plain("06:00:01: 1A01 created at Bay")],
        cut: false,
    });
    let [Effect::SaveLog { file_name, text }] = effects.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(file_name, "Log 25-12-2026 09.08.07; Peak.txt");
    assert!(text.starts_with("Performance Log:\nTimetable: Peak\n"));
    assert!(text.contains("06:00:01: 1A01 created at Bay"));
    assert!(text.contains("Performance summary:"));
    assert_eq!(session.notice, None);
}

#[test]
fn says_so_when_the_engine_cannot_give_the_log() {
    let said = Some("Nothing was saved. The simulation is not running.");
    let mut session = open();
    session.show(sim_view());
    session.save_performance_log(NOW);
    let id = session.last_id();
    let result = refused();
    session.receive(FromEngine::CommandResult { id, result });
    assert_eq!(session.notice.as_deref(), said);

    let mut session = open();
    session.show(sim_view());
    session.save_performance_log(NOW);
    session.receive(FromEngine::Error("broken".to_owned()));
    assert_eq!(session.notice.as_deref(), said);
    session.set_notice(None);
    session.save_performance_log(NOW);
    assert_eq!(session.notice.as_deref(), said);
}

#[test]
fn saves_no_log_before_there_is_a_view() {
    let mut session = open();
    session.save_performance_log(NOW);
    assert!(session.wire.borrow().sent.is_empty());
}

#[test]
fn says_when_a_fresh_snapshot_is_in() {
    let mut session = open();
    let id = session.refresh_snapshot().unwrap();
    let result = CommandResult::done();
    assert_eq!(
        session.receive(FromEngine::CommandResult { id, result }),
        [Effect::SnapshotReady(id)]
    );
}
