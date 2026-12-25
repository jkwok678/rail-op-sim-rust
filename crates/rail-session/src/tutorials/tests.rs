use rail_core::elements::{Font, Text};
use rail_core::enums::{ExitType, SignalType, StraightType, SwitchType};
use rail_core::map::connectivity::connectivity_report;
use rail_core::map::{NamedRef, RailMap};
use rail_core::timetable::{
    Action, Cell, FinishExit, Service, Severity, StartNew, Stop, Timetable, TrainSpec,
    validate_timetable,
};
use rail_core::track::{DEFAULT_MAIN_SPEED, Subtype, TrackData};
use rail_sim::engine::{Engine, EngineOptions};
use rail_sim::types::{RouteKind, RunState, SimCommand, TrainStatus, WaitReason};
use rail_sim::view_types::{LockedRouteView, RouteView, SimView, TrainView};

use super::*;
use crate::documents::{PASSING_LOOP, SCENARIOS, TUTORIAL, load_scenario, problem_cells};
use crate::saves::AppMode;
use crate::session::SessionStatus;
use crate::test_fixtures::{seg, sim_view, train_view};
use crate::train_menu::{TrainMenuItemId, train_menu_items};

fn cell(gx: i32, gy: i32) -> Cell {
    Cell { gx, gy }
}

fn empty_timetable() -> Timetable {
    Timetable {
        version: 1,
        title: None,
        start_time: 0.0,
        services: Vec::new(),
        comments: Vec::new(),
    }
}

fn default_train() -> TrainSpec {
    TrainSpec {
        start_speed_kmh: 60.0,
        max_speed_kmh: 80.0,
        mass_tonnes: 100.0,
        brake_force_tonnes: 50.0,
        power_kw: 1000.0,
        signaller_speed_kmh: None,
    }
}

struct SimHarness {
    engine: Engine,
    runner: TutorialRunner,
    view: SimView,
    cancel_armed: bool,
    show_summary: bool,
}

impl SimHarness {
    fn new(map: &RailMap, timetable: Timetable, lesson: LessonId) -> Self {
        let engine = Engine::new(EngineOptions::new(map, timetable)).expect("engine");
        let view = engine.view();
        let mut runner = TutorialRunner::new(lesson);
        runner.on_view_change(None, Some(&view), None);
        Self {
            engine,
            runner,
            view,
            cancel_armed: false,
            show_summary: false,
        }
    }

    fn restart(&mut self, map: &RailMap, timetable: Timetable) {
        self.engine = Engine::new(EngineOptions::new(map, timetable)).expect("engine");
        self.runner.on_view_change(Some(&self.view), None, None);
        self.view = self.engine.view();
        self.runner.on_view_change(None, Some(&self.view), None);
        self.cancel_armed = false;
        self.show_summary = false;
    }

    fn sync(&mut self) {
        let before = self.view.clone();
        let after = self.engine.view();
        self.runner
            .on_view_change(Some(&before), Some(&after), None);
        self.view = after;
    }

    fn cmd(&mut self, command: SimCommand) {
        let result = self.engine.handle(command);
        assert!(result.ok, "command refused: {:?}", result.message);
        self.sync();
    }

    fn set_route(&mut self, from: Cell, to: Cell, kind: RouteKind) {
        self.cmd(SimCommand::SetRoute {
            from,
            to,
            kind,
            via: Vec::new(),
        });
    }

    fn cancel_route(&mut self, at: Cell, lock: bool) {
        self.cmd(SimCommand::CancelRoute { at, lock });
    }

    fn run_or_pause(&mut self) {
        let cmd = if self.view.run == RunState::Running {
            SimCommand::Pause
        } else {
            SimCommand::Run
        };
        self.cmd(cmd);
    }

    fn step(&mut self, seconds: f64) {
        self.engine.advance(seconds);
        self.sync();
    }

    fn run_until(&mut self, mut done: impl FnMut(&Self) -> bool, max_sim_seconds: f64) -> f64 {
        let start = self.view.time;
        let dt = 0.25 * self.view.speed.max(1.0);
        while !done(self) {
            if self.view.time - start > max_sim_seconds {
                let card = self.card();
                panic!(
                    "timed out at step {} ({}): {}",
                    card.step, card.title, card.text
                );
            }
            self.step(dt);
        }
        self.view.time - start
    }

    fn card(&self) -> LessonCard {
        let session = OperateSession {
            view: Some(&self.view),
            status: SessionStatus::Ready,
            cancel_armed: self.cancel_armed,
            show_summary: self.show_summary,
        };
        self.runner.operate_card(&session, false).expect("card")
    }
}

fn add_track(map: &mut RailMap, data: TrackData, gx: i32, gy: i32) {
    map.add_track(data, gx, gy).expect("add track");
}

fn lay_practice_line(map: &mut RailMap, x: i32, y: i32) {
    map.set_image_size(1.0);
    add_track(
        map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        x,
        y,
    );
    for dx in [1, 3, 4, 5, 6, 8] {
        add_track(
            map,
            TrackData::Straight {
                subtype: StraightType::StraightH,
                platform1: false,
                platform2: false,
                level_crossing: false,
            },
            x + dx,
            y,
        );
    }
    for dx in [2, 7] {
        add_track(
            map,
            TrackData::Signal {
                subtype: SignalType::SignalRight,
                aspect: 3,
                platform1: false,
                platform2: false,
            },
            x + dx,
            y,
        );
    }
    add_track(
        map,
        TrackData::Exit {
            subtype: ExitType::ExitRight,
        },
        x + 9,
        y,
    );
}

fn set_platform(map: &mut RailMap, gx: i32, gy: i32) {
    let id = map.track_id_at(gx, gy).expect("track at platform");
    map.set_platform1(id, true);
}

fn name_platform(map: &mut RailMap, gx: i32, gy: i32, name: &str) {
    let text_id = map.add_text(Text::new(
        f64::from(gx),
        f64::from(gy),
        name,
        Font::new("sans-serif", 12.0),
    ));
    let id = map.track_id_at(gx, gy).expect("track at name");
    map.set_name(NamedRef::Track(id), Some(text_id));
}

fn set_speed(map: &mut RailMap, start_x: i32, end_x: i32, gy: i32, speed: f64) {
    for gx in start_x..=end_x {
        if let Some(id) = map.track_id_at(gx, gy) {
            map.set_main_speed(id, speed);
        }
    }
}

fn set_east_direction(map: &mut RailMap, start_x: i32, end_x: i32, gy: i32) {
    for gx in start_x..=end_x {
        if let Some(id) = map.track_id_at(gx, gy) {
            map.add_preferred_direction(id, 3, 5);
        }
    }
}

fn set_west_direction(map: &mut RailMap, start_x: i32, end_x: i32, gy: i32) {
    for gx in start_x..=end_x {
        if let Some(id) = map.track_id_at(gx, gy) {
            map.add_preferred_direction(id, 5, 3);
        }
    }
}

fn build_complete_practice_line(x: i32, y: i32, name: &str) -> RailMap {
    let mut map = RailMap::new();
    lay_practice_line(&mut map, x, y);
    set_platform(&mut map, x + 4, y);
    set_platform(&mut map, x + 5, y);
    name_platform(&mut map, x + 4, y, name);
    name_platform(&mut map, x + 5, y, name);
    set_speed(&mut map, x, x + 9, y, 100.0);
    set_east_direction(&mut map, x, x + 9, y);
    map
}

fn default_editor<'a>(
    connectivity: Option<&'a rail_core::map::connectivity::ConnectivityReport>,
    total_tracks: usize,
) -> BuildEditorSnapshot<'a> {
    BuildEditorSnapshot {
        tool: BuildTool::Select,
        selected_kind: None,
        selected_subtype: None,
        section_start: false,
        section_has_tracks: false,
        direction_start: false,
        direction_erase: false,
        total_tracks,
        connectivity,
        first_issue: None,
    }
}

// ---------------------------------------------------------------------------
// Metadata & runner
// ---------------------------------------------------------------------------

#[test]
fn lesson_metadata_and_modes_match_chain() {
    assert_eq!(LessonId::ALL.len(), 5);
    assert_eq!(LessonId::Operate.steps(), TUTORIAL_STEPS);
    assert_eq!(LessonId::Build.steps(), BUILD_STEPS);
    assert_eq!(LessonId::Timetable.steps(), TIMETABLE_STEPS);
    assert_eq!(LessonId::Pass.steps(), PASS_STEPS);
    assert_eq!(LessonId::Control.steps(), CONTROL_STEPS);

    assert_eq!(LessonId::Operate.next(), Some(LessonId::Build));
    assert_eq!(LessonId::Build.next(), Some(LessonId::Timetable));
    assert_eq!(LessonId::Timetable.next(), Some(LessonId::Pass));
    assert_eq!(LessonId::Pass.next(), Some(LessonId::Control));
    assert_eq!(LessonId::Control.next(), None);

    assert!(LessonId::Operate.allows_mode(AppMode::Operate));
    assert!(!LessonId::Operate.allows_mode(AppMode::Railway));
    assert!(LessonId::Build.allows_mode(AppMode::Railway));
    assert!(!LessonId::Build.allows_mode(AppMode::Timetable));
    assert!(LessonId::Timetable.allows_mode(AppMode::Timetable));
    assert!(LessonId::Timetable.allows_mode(AppMode::Operate));
    assert!(!LessonId::Timetable.allows_mode(AppMode::Railway));
}

#[test]
fn runner_ignores_wrong_card_queries() {
    let runner = TutorialRunner::new(LessonId::Build);
    let session = OperateSession {
        view: None,
        status: SessionStatus::Idle,
        cancel_armed: false,
        show_summary: false,
    };
    assert!(runner.operate_card(&session, false).is_none());
}

// ---------------------------------------------------------------------------
// Operate tutorial
// ---------------------------------------------------------------------------

#[test]
fn tutorial_scenario_is_complete_and_not_offered_in_scenarios_list() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    assert!(connectivity_report(&railway.map).complete);
    assert!(validate_timetable(&timetable.timetable, Some(&railway.map)).is_empty());
    assert!(!SCENARIOS.iter().any(|s| s.id == TUTORIAL.id));
}

#[test]
fn operate_reaches_every_step_in_order() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    let sig1 = cell(4, 0);
    let sig2 = cell(12, 0);
    let east = cell(15, 0);

    let mut titles = vec![h.card().title];
    assert!(h.card().can_next);
    assert!(!h.card().can_restart);

    h.runner.advance_next();
    titles.push(h.card().title);
    h.set_route(sig1, sig2, RouteKind::Preferred);
    titles.push(h.card().title);
    h.cmd(SimCommand::SetSpeed { speed: 4.0 });
    h.run_or_pause();
    titles.push(h.card().title);
    assert_eq!(h.view.speed, 4.0);

    let until_call = h.run_until(|s| s.card().step == 5, 240.0);
    assert!((until_call - 55.0).abs() < 15.0);
    titles.push(h.card().title);
    assert!(h.view.actions_due.iter().any(|a| a.headcode == "1T01"));

    h.set_route(sig2, east, RouteKind::Preferred);
    h.run_until(
        |s| !s.view.routes.is_empty() && s.card().text.starts_with("The route is set"),
        30.0,
    );
    let until_gone = h.run_until(|s| s.card().step == 6, 300.0);
    assert!((until_gone - 110.0).abs() < 40.0);
    titles.push(h.card().title);

    h.set_route(sig1, sig2, RouteKind::Preferred);
    h.run_until(|s| !s.view.routes.is_empty(), 20.0);
    assert!(
        h.card()
            .text
            .contains("press Cancel (C), then right-click Signal 1")
    );
    h.cancel_armed = true;
    assert!(h.card().text.starts_with("Now right-click Signal 1"));
    h.cancel_route(sig1, false);
    titles.push(h.card().title);

    assert_eq!(
        titles,
        vec![
            "Welcome",
            "Set a route",
            "Start the clock",
            "Watch the train call",
            "Let the train leave",
            "Cancel a route",
            "That's it",
        ]
    );
    assert_eq!(titles.len(), TUTORIAL_STEPS);
    assert!(h.card().text.contains("Cancel is still on"));
}

#[test]
fn operate_passes_over_steps_already_done() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    assert_eq!(h.card().step, 3);
    h.set_route(cell(12, 0), cell(15, 0), RouteKind::Preferred);
    h.run_or_pause();
    assert_eq!(h.card().step, 4);
    h.run_until(|s| s.card().step == 5, 240.0);
    assert!(h.card().text.starts_with("The route is set"));
    h.run_until(|s| s.card().step == 6, 360.0);
}

#[test]
fn operate_waits_at_route_when_clock_started_first() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h.run_or_pause();
    assert_eq!(h.card().step, 2);
    h.run_until(
        |s| {
            s.view
                .trains
                .first()
                .is_some_and(|t| t.wait == Some(WaitReason::Signal))
        },
        180.0,
    );
    assert_eq!(h.card().step, 2);
    assert!(!h.card().stuck);
    h.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    h.run_until(|s| s.card().step == 5, 240.0);
}

#[test]
fn operate_goes_back_when_route_cancelled_before_train_arrives() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h.runner.advance_next();
    h.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    h.cancel_route(cell(4, 0), false);
    assert_eq!(h.card().step, 2);
    h.set_route(cell(4, 0), cell(15, 0), RouteKind::Preferred);
    h.run_or_pause();
    h.run_until(|s| s.card().step == 5, 240.0);
    h.run_until(|s| s.card().step == TUTORIAL_STEPS, 360.0);
}

#[test]
fn operate_works_with_auto_routes() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h.cmd(SimCommand::SetAllAutoRoutes);
    h.run_or_pause();
    h.run_until(|s| s.card().step == 6, 480.0);
    assert!(h.card().text.contains("right-click"));
    h.cancel_route(cell(4, 0), false);
    assert_eq!(h.card().step, TUTORIAL_STEPS);
}

#[test]
fn operate_explains_wrong_route_pause_and_cancel_armed() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h.set_route(cell(4, 0), cell(7, 0), RouteKind::Unrestricted);
    assert_eq!(h.card().step, 2);
    assert!(h.card().text.starts_with("That route does not go"));
    h.cancel_route(cell(4, 0), false);
    assert!(h.card().text.starts_with("Click Signal 1"));

    h.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    h.run_or_pause();
    h.run_or_pause();
    assert_eq!(h.card().step, 4);
    assert!(h.card().text.contains("The clock is paused"));
    h.cancel_route(cell(4, 0), false);
    h.cancel_armed = true;
    assert!(h.card().text.starts_with("Turn off Cancel (C) first"));
}

#[test]
fn operate_handles_locked_routes_under_and_ahead_of_train() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");

    // Locked under the train
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    h.run_or_pause();
    h.run_until(
        |s| {
            s.view
                .trains
                .first()
                .and_then(|t| t.segs.last())
                .is_some_and(|seg| seg.gx == 6)
        },
        180.0,
    );
    h.cancel_route(cell(7, 0), true);
    assert_eq!(h.card().step, 4);
    assert!(!h.card().stuck);
    assert!(h.card().text.contains("stays locked for two minutes"));
    h.run_until(|s| s.card().step == 5, 240.0);
    h.set_route(cell(12, 0), cell(15, 0), RouteKind::Preferred);
    h.run_until(|s| s.card().step == TUTORIAL_STEPS, 360.0);

    // Locked ahead of the train
    let mut h2 = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h2.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    h2.run_or_pause();
    h2.run_until(
        |s| {
            s.view
                .trains
                .first()
                .and_then(|t| t.segs.last())
                .is_some_and(|seg| seg.gx == 3)
        },
        180.0,
    );
    h2.cancel_route(cell(4, 0), true);
    assert_eq!(h2.card().step, 2);
    assert!(!h2.card().stuck);
    h2.run_until(|s| s.view.locked_routes.is_empty(), 240.0);
    assert!(!h2.card().text.contains("locked"));
    h2.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    h2.run_until(|s| s.card().step == 5, 240.0);
}

#[test]
fn operate_reports_stuck_for_removed_harmed_skipped_and_error() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Operate,
    );
    h.run_or_pause();
    h.run_until(|s| s.view.trains.len() == 1, 120.0);
    let train_id = h.view.trains.first().expect("train").id;
    h.cmd(SimCommand::TakeControl { train_id });
    h.cmd(SimCommand::Stop { train_id });
    h.run_until(
        |s| s.view.trains.first().is_some_and(|t| t.speed_kmh == 0.0),
        120.0,
    );
    h.cmd(SimCommand::RemoveTrain { train_id });
    assert!(h.card().stuck);
    assert!(h.card().text.contains("Press Start again"));

    h.restart(&railway.map, (*timetable.timetable).clone());
    assert_eq!(h.card().step, 2);
    assert!(!h.card().stuck);

    for status in [
        TrainStatus::Crashed,
        TrainStatus::Derailed,
        TrainStatus::Spad,
    ] {
        let mut view = sim_view();
        view.run = RunState::Running;
        view.trains.push(TrainView {
            status,
            ..train_view()
        });
        let session = OperateSession {
            view: Some(&view),
            status: SessionStatus::Ready,
            cancel_armed: false,
            show_summary: false,
        };
        let progress = note_operate_progress(OperateProgress::default(), None, Some(&view));
        assert!(operate_card(&progress, &session, false).stuck);
    }

    let mut skipped = sim_view();
    skipped.trains.push(TrainView {
        timetable_index: 2,
        ..train_view()
    });
    let session = OperateSession {
        view: Some(&skipped),
        status: SessionStatus::Ready,
        cancel_armed: false,
        show_summary: false,
    };
    assert!(operate_card(&OperateProgress::default(), &session, false).stuck);

    let failed = OperateSession {
        view: None,
        status: SessionStatus::Error,
        cancel_armed: false,
        show_summary: false,
    };
    assert!(
        operate_card(&OperateProgress::default(), &failed, false)
            .text
            .starts_with("The simulation stopped")
    );
}

// ---------------------------------------------------------------------------
// Build tutorial
// ---------------------------------------------------------------------------

#[test]
fn build_reaches_every_step_in_order() {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    let mut titles = Vec::new();
    let mut intro_read = false;

    let report = connectivity_report(&map);
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert_eq!(card.step, 1);
    assert!(card.can_next);
    assert!(!card.can_restart);
    titles.push(card.title);

    intro_read = true;
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert!(card.text.contains("Choose Add (2)") && card.text.contains("EXITLEFT"));
    titles.push(card.title);

    // West exit
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        0,
        0,
    );
    let line = read_practice_line(&map);
    let report = connectivity_report(&map);
    let ed = BuildEditorSnapshot {
        tool: BuildTool::Add,
        selected_kind: Some("exit"),
        selected_subtype: Some("EXITLEFT"),
        ..default_editor(Some(&report), map.total_track())
    };
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &ed,
        },
        false,
    );
    assert!(card.text.contains("back arrow") && card.text.contains("STRAIGHTH"));

    // Straight + Signal 1 -> step 3
    add_track(
        &mut map,
        TrackData::Straight {
            subtype: StraightType::StraightH,
            platform1: false,
            platform2: false,
            level_crossing: false,
        },
        1,
        0,
    );
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert!(card.text.contains("SIGNALRIGHT"));

    add_track(
        &mut map,
        TrackData::Signal {
            subtype: SignalType::SignalRight,
            aspect: 3,
            platform1: false,
            platform2: false,
        },
        2,
        0,
    );
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert_eq!(card.step, 3);
    titles.push(card.title);

    // 3 of 4 station straights
    for gx in [3, 4, 5] {
        add_track(
            &mut map,
            TrackData::Straight {
                subtype: StraightType::StraightH,
                platform1: false,
                platform2: false,
                level_crossing: false,
            },
            gx,
            0,
        );
    }
    let line = read_practice_line(&map);
    let ed = BuildEditorSnapshot {
        tool: BuildTool::Add,
        selected_kind: Some("straight"),
        selected_subtype: Some("STRAIGHTH"),
        ..default_editor(Some(&report), map.total_track())
    };
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &ed,
        },
        false,
    );
    assert_eq!(
        card.text,
        "The station needs one more straight. Click the next square to the right."
    );

    // 4th straight -> step 4
    add_track(
        &mut map,
        TrackData::Straight {
            subtype: StraightType::StraightH,
            platform1: false,
            platform2: false,
            level_crossing: false,
        },
        6,
        0,
    );
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert_eq!(card.step, 4);
    titles.push(card.title);

    // Signal 2, straight, east exit -> step 5
    add_track(
        &mut map,
        TrackData::Signal {
            subtype: SignalType::SignalRight,
            aspect: 3,
            platform1: false,
            platform2: false,
        },
        7,
        0,
    );
    add_track(
        &mut map,
        TrackData::Straight {
            subtype: StraightType::StraightH,
            platform1: false,
            platform2: false,
            level_crossing: false,
        },
        8,
        0,
    );
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert!(card.text.contains("EXITRIGHT"));

    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitRight,
        },
        9,
        0,
    );
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert_eq!(card.step, 5);
    titles.push(card.title);

    set_platform(&mut map, 4, 0);
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert!(card.text.contains("needs one more"));

    set_platform(&mut map, 5, 0);
    let line = read_practice_line(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert_eq!(card.step, 6);
    titles.push(card.title);

    name_platform(&mut map, 4, 0, "Elmfield");
    name_platform(&mut map, 5, 0, "Elmfield");
    let line = read_practice_line(&map);
    let ed_sec = BuildEditorSnapshot {
        tool: BuildTool::Section,
        ..default_editor(Some(&report), map.total_track())
    };
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &ed_sec,
        },
        false,
    );
    assert_eq!(card.step, 7);
    assert!(card.text.contains("starts"));
    titles.push(card.title);

    let ed_sec_mid = BuildEditorSnapshot {
        tool: BuildTool::Section,
        section_start: true,
        ..default_editor(Some(&report), map.total_track())
    };
    assert!(
        build_card(
            &BuildSession {
                intro_read,
                line: &line,
                editor: &ed_sec_mid,
            },
            false,
        )
        .text
        .contains("the limit ends")
    );

    let ed_sec_apply = BuildEditorSnapshot {
        tool: BuildTool::Section,
        section_has_tracks: true,
        ..default_editor(Some(&report), map.total_track())
    };
    assert!(
        build_card(
            &BuildSession {
                intro_read,
                line: &line,
                editor: &ed_sec_apply,
            },
            false,
        )
        .text
        .contains("press Apply")
    );

    set_speed(&mut map, 0, 9, 0, 100.0);
    let line = read_practice_line(&map);
    let report = connectivity_report(&map);
    let ed_dir = BuildEditorSnapshot {
        tool: BuildTool::Direction,
        ..default_editor(Some(&report), map.total_track())
    };
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &ed_dir,
        },
        false,
    );
    assert_eq!(card.step, 8);
    assert!(card.text.contains("left first"));
    titles.push(card.title);

    let ed_dir_end = BuildEditorSnapshot {
        tool: BuildTool::Direction,
        direction_start: true,
        ..default_editor(Some(&report), map.total_track())
    };
    assert!(
        build_card(
            &BuildSession {
                intro_read,
                line: &line,
                editor: &ed_dir_end,
            },
            false,
        )
        .text
        .contains("exit on the right")
    );

    set_east_direction(&mut map, 0, 9, 0);
    let line = read_practice_line(&map);
    let report = connectivity_report(&map);
    let card = build_card(
        &BuildSession {
            intro_read,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert_eq!(card.step, BUILD_STEPS);
    assert!(card.text.contains("call at Elmfield"));
    assert!(card.can_restart);
    titles.push(card.title);

    assert_eq!(
        titles,
        vec![
            "Welcome",
            "The way in",
            "The station track",
            "The way out",
            "Add two platforms",
            "Name the station",
            "Set a speed limit",
            "Set the direction",
            "That's it",
        ]
    );
}

#[test]
fn build_detects_faults_wrong_direction_and_stray_piece() {
    // Wrong-way signal
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        0,
        0,
    );
    add_track(
        &mut map,
        TrackData::Straight {
            subtype: StraightType::StraightH,
            platform1: false,
            platform2: false,
            level_crossing: false,
        },
        1,
        0,
    );
    add_track(
        &mut map,
        TrackData::Signal {
            subtype: SignalType::SignalLeft,
            aspect: 3,
            platform1: false,
            platform2: false,
        },
        2,
        0,
    );
    let line = read_practice_line(&map);
    assert_eq!(line.fault, Some(FaultKind::WrongWaySignal));
    let report = connectivity_report(&map);
    let card = build_card(
        &BuildSession {
            intro_read: true,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert!(card.text.starts_with("Piece 3 from the left"));
    assert!(card.text.contains("facing the wrong way"));
    assert!(card.text.contains("Choose Add (2), then right-click it"));

    // Unjoined signal
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        0,
        0,
    );
    add_track(
        &mut map,
        TrackData::Straight {
            subtype: StraightType::StraightH,
            platform1: false,
            platform2: false,
            level_crossing: false,
        },
        1,
        0,
    );
    add_track(
        &mut map,
        TrackData::Signal {
            subtype: SignalType::SignalUp,
            aspect: 3,
            platform1: false,
            platform2: false,
        },
        2,
        0,
    );
    assert_eq!(read_practice_line(&map).fault, Some(FaultKind::Unjoined));

    // Short station
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        0,
        0,
    );
    for gx in [1, 3] {
        add_track(
            &mut map,
            TrackData::Straight {
                subtype: StraightType::StraightH,
                platform1: false,
                platform2: false,
                level_crossing: false,
            },
            gx,
            0,
        );
    }
    for gx in [2, 4] {
        add_track(
            &mut map,
            TrackData::Signal {
                subtype: SignalType::SignalRight,
                aspect: 3,
                platform1: false,
                platform2: false,
            },
            gx,
            0,
        );
    }
    assert_eq!(
        read_practice_line(&map).fault,
        Some(FaultKind::ShortStation)
    );

    // Extra signal
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        0,
        0,
    );
    for gx in [1, 3, 4, 5, 6] {
        add_track(
            &mut map,
            TrackData::Straight {
                subtype: StraightType::StraightH,
                platform1: false,
                platform2: false,
                level_crossing: false,
            },
            gx,
            0,
        );
    }
    for gx in [2, 7, 8] {
        add_track(
            &mut map,
            TrackData::Signal {
                subtype: SignalType::SignalRight,
                aspect: 3,
                platform1: false,
                platform2: false,
            },
            gx,
            0,
        );
    }
    assert_eq!(read_practice_line(&map).fault, Some(FaultKind::ExtraSignal));

    // Early exit
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        0,
        0,
    );
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitRight,
        },
        1,
        0,
    );
    assert_eq!(read_practice_line(&map).fault, Some(FaultKind::EarlyExit));

    // Other piece
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    add_track(
        &mut map,
        TrackData::Exit {
            subtype: ExitType::ExitLeft,
        },
        0,
        0,
    );
    add_track(
        &mut map,
        TrackData::Straight {
            subtype: StraightType::StraightH,
            platform1: false,
            platform2: false,
            level_crossing: false,
        },
        1,
        0,
    );
    add_track(
        &mut map,
        TrackData::Signal {
            subtype: SignalType::SignalRight,
            aspect: 3,
            platform1: false,
            platform2: false,
        },
        2,
        0,
    );
    add_track(
        &mut map,
        TrackData::Switch {
            subtype: SwitchType::SwitchTight1,
            platform1: false,
            platform2: false,
        },
        3,
        0,
    );
    assert_eq!(read_practice_line(&map).fault, Some(FaultKind::OtherPiece));

    // Wrong-way directions still ask for directions eastbound
    let mut map = RailMap::new();
    lay_practice_line(&mut map, 0, 0);
    set_platform(&mut map, 4, 0);
    set_platform(&mut map, 5, 0);
    name_platform(&mut map, 4, 0, "Elmfield");
    name_platform(&mut map, 5, 0, "Elmfield");
    set_speed(&mut map, 0, 9, 0, 100.0);
    set_west_direction(&mut map, 0, 9, 0);
    let report = connectivity_report(&map);
    assert!(report.complete);
    let line = read_practice_line(&map);
    let ed_dir = BuildEditorSnapshot {
        tool: BuildTool::Direction,
        ..default_editor(Some(&report), map.total_track())
    };
    let card = build_card(
        &BuildSession {
            intro_read: true,
            line: &line,
            editor: &ed_dir,
        },
        false,
    );
    assert_eq!(card.title, "Set the direction");
    assert!(card.text.contains("left first"));

    // Stray piece on map
    let mut map = build_complete_practice_line(0, 0, "Elmfield");
    add_track(
        &mut map,
        TrackData::Straight {
            subtype: StraightType::StraightH,
            platform1: false,
            platform2: false,
            level_crossing: false,
        },
        3,
        5,
    );
    let report = connectivity_report(&map);
    let first_issue = problem_cells(&map, &report).first().copied();
    let line = read_practice_line(&map);
    let ed = BuildEditorSnapshot {
        first_issue,
        ..default_editor(Some(&report), map.total_track())
    };
    let card = build_card(
        &BuildSession {
            intro_read: true,
            line: &line,
            editor: &ed,
        },
        false,
    );
    assert!(card.text.contains("something else on the map at (3, 5)"));
    assert_eq!(DEFAULT_MAIN_SPEED, 200.0);
    assert_eq!(
        Subtype::Signal(SignalType::SignalRight).as_str(),
        "SIGNALRIGHT"
    );
}

#[test]
fn build_works_at_negative_coordinates() {
    let map = build_complete_practice_line(-20, 3, "Westbrook");
    let report = connectivity_report(&map);
    let line = read_practice_line(&map);
    assert!(runs_east(&line));
    assert_eq!(station_name(&line), Some("Westbrook"));
    let card = build_card(
        &BuildSession {
            intro_read: true,
            line: &line,
            editor: &default_editor(Some(&report), map.total_track()),
        },
        false,
    );
    assert_eq!(card.step, BUILD_STEPS);
}

// ---------------------------------------------------------------------------
// Timetable tutorial
// ---------------------------------------------------------------------------

fn oakridge() -> PracticeRailway {
    PracticeRailway {
        west_exit: cell(-4, 2),
        next_cell: cell(-3, 2),
        signal1: cell(-2, 2),
        signal2: cell(3, 2),
        east_exit: cell(5, 2),
        station: "Oakridge".to_owned(),
    }
}

fn make_timetable(
    start_time: f64,
    train_time: f64,
    arrive: f64,
    depart: f64,
    exit_time: f64,
    railway: &PracticeRailway,
) -> Timetable {
    Timetable {
        version: 1,
        title: None,
        start_time,
        services: vec![Service {
            reference: "1A01".to_owned(),
            description: None,
            train: Some(default_train()),
            actions: vec![
                Action::StartNew(StartNew {
                    warning: None,
                    time: train_time,
                    rear: railway.west_exit,
                    front: railway.next_cell,
                    signaller_control: None,
                }),
                Action::Stop(Stop {
                    warning: None,
                    location: railway.station.clone(),
                    arrive: Some(arrive),
                    depart: Some(depart),
                    min_dwell_seconds: None,
                }),
                Action::FinishExit(FinishExit {
                    warning: None,
                    time: exit_time,
                    exits: vec![railway.east_exit],
                }),
            ],
            repeat: None,
        }],
        comments: Vec::new(),
    }
}

#[test]
fn practice_railway_extracts_landmarks_and_rejects_incomplete() {
    let map = build_complete_practice_line(-4, 2, "Oakridge");
    assert_eq!(
        practice_railway(&read_practice_line(&map)),
        Some(oakridge())
    );

    let (tutorial_rail, _) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    assert_eq!(
        practice_railway(&read_practice_line(&tutorial_rail.map)),
        Some(PracticeRailway {
            west_exit: cell(0, 0),
            next_cell: cell(1, 0),
            signal1: cell(4, 0),
            signal2: cell(12, 0),
            east_exit: cell(15, 0),
            station: "Elmfield".to_owned(),
        })
    );

    let mut incomplete = RailMap::new();
    lay_practice_line(&mut incomplete, 0, 0);
    assert!(practice_railway(&read_practice_line(&incomplete)).is_none());
}

#[test]
fn timetable_reaches_all_nine_steps_on_user_built_line() {
    let railway = oakridge();
    let map = build_complete_practice_line(-4, 2, "Oakridge");
    let mut titles = Vec::new();
    let base_op = OperateSession {
        view: None,
        status: SessionStatus::Idle,
        cancel_armed: false,
        show_summary: false,
    };

    // Step 1
    let mut tt = empty_timetable();
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: None,
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 1);
    assert!(!c.can_next);
    assert!(!c.can_restart);
    titles.push(c.title);

    // Step 2
    tt.start_time = 6.0 * 3600.0;
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: None,
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 2);
    titles.push(c.title);

    // Step 3 (with cell pick prompts)
    tt.services.push(Service {
        reference: "1A01".to_owned(),
        description: None,
        train: Some(default_train()),
        actions: Vec::new(),
        repeat: None,
    });
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: Some("1A01"),
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 3);
    assert!(c.text.contains("Start a new train"));
    titles.push(c.title);

    tt.services[0].actions.push(Action::StartNew(StartNew {
        warning: None,
        time: 6.0 * 3600.0,
        rear: cell(0, 0),
        front: cell(0, 0),
        signaller_control: None,
    }));
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: Some("1A01"),
            selected_action_index: Some(0),
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert!(c.text.contains("Rear is at (0, 0), not your west exit"));

    let c_pick = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: Some("1A01"),
            selected_action_index: Some(0),
            pending_pick_field: Some(PickField::Rear),
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert!(c_pick.text.contains("Click the west exit on the map"));

    // Step 4
    tt.services[0].actions[0] = Action::StartNew(StartNew {
        warning: None,
        time: 6.0 * 3600.0,
        rear: railway.west_exit,
        front: railway.next_cell,
        signaller_control: None,
    });
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: Some("1A01"),
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 4);
    titles.push(c.title);

    // Step 5
    tt.services[0].actions.push(Action::Stop(Stop {
        warning: None,
        location: "Oakridge".to_owned(),
        arrive: Some(6.0 * 3600.0 + 60.0),
        depart: Some(6.0 * 3600.0 + 120.0),
        min_dwell_seconds: None,
    }));
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: Some("1A01"),
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 5);
    titles.push(c.title);

    // Step 6
    tt.services[0].actions.push(Action::FinishExit(FinishExit {
        warning: None,
        time: 6.0 * 3600.0 + 180.0,
        exits: vec![railway.east_exit],
    }));
    let issues = validate_timetable(&tt, Some(&map));
    assert!(issues.is_empty());
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &issues,
            selected_service_ref: Some("1A01"),
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 6);
    assert!(c.text.contains("No problems found"));
    titles.push(c.title);

    // Steps 7–9 in the real engine
    let mut engine = Engine::new(EngineOptions::new(&map, tt.clone())).expect("engine");
    let mut runner = TutorialRunner::new(LessonId::Timetable);
    let mut view = engine.view();
    let card_now = |runner: &TutorialRunner, view: &SimView| {
        runner
            .timetable_card(
                &TimetableSession {
                    railway: &railway,
                    mode: AppMode::Operate,
                    timetable: &tt,
                    issues: &[],
                    selected_service_ref: Some("1A01"),
                    selected_action_index: None,
                    pending_pick_field: None,
                    operate: OperateSession {
                        view: Some(view),
                        status: SessionStatus::Ready,
                        cancel_armed: false,
                        show_summary: false,
                    },
                    progress: TimetableRunProgress::default(),
                },
                false,
            )
            .expect("timetable card")
    };
    let c = card_now(&runner, &view);
    assert_eq!(c.step, 7);
    titles.push(c.title);

    assert!(
        engine
            .handle(SimCommand::SetRoute {
                from: railway.signal1,
                to: railway.signal2,
                kind: RouteKind::Preferred,
                via: Vec::new(),
            })
            .ok
    );
    assert!(
        engine
            .handle(SimCommand::SetRoute {
                from: railway.signal2,
                to: railway.east_exit,
                kind: RouteKind::Preferred,
                via: Vec::new(),
            })
            .ok
    );
    view = engine.view();
    assert!(
        card_now(&runner, &view)
            .text
            .contains("Both routes are set")
    );
    assert!(engine.handle(SimCommand::SetSpeed { speed: 4.0 }).ok);
    assert!(engine.handle(SimCommand::Run).ok);
    let before = view;
    view = engine.view();
    runner.on_view_change(Some(&before), Some(&view), Some(&railway));

    let c = card_now(&runner, &view);
    assert_eq!(c.step, 8);
    assert!(c.can_restart);
    titles.push(c.title);

    let mut saw_dwelling = false;
    let mut saw_heading_out = false;
    for _ in 0..400 {
        let prev = view;
        engine.advance(1.0);
        view = engine.view();
        runner.on_view_change(Some(&prev), Some(&view), Some(&railway));
        let card = card_now(&runner, &view);
        if card.text.contains("standing at Oakridge") {
            saw_dwelling = true;
        }
        if card.text.contains("heading out") {
            saw_heading_out = true;
        }
        if card.step == 9 {
            break;
        }
    }
    assert!(saw_dwelling);
    assert!(saw_heading_out);
    let final_card = card_now(&runner, &view);
    assert_eq!(final_card.step, 9);
    titles.push(final_card.title);

    assert_eq!(
        titles,
        vec![
            "Set when the day starts",
            "Add a service",
            "Start a new train",
            "Stop at the station",
            "Leave the map",
            "Open Operate",
            "Set both routes and press Run",
            "Watch your train",
            "That's it",
        ]
    );
    assert_eq!(titles.len(), TIMETABLE_STEPS);

    // Leaving Operate resets run progress
    runner.on_mode_change(AppMode::Timetable);
    assert_eq!(
        runner.progress(),
        &TutorialProgressState::Timetable(TimetableRunProgress::default())
    );
}

#[test]
fn timetable_custom_times_issues_and_hints() {
    let railway = oakridge();
    let base_op = OperateSession {
        view: None,
        status: SessionStatus::Idle,
        cancel_armed: false,
        show_summary: false,
    };

    // Custom times 08:00
    let tt = make_timetable(
        8.0 * 3600.0,
        8.0 * 3600.0,
        8.0 * 3600.0 + 60.0,
        8.0 * 3600.0 + 120.0,
        8.0 * 3600.0 + 180.0,
        &railway,
    );
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &tt,
            issues: &[],
            selected_service_ref: Some("1A01"),
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 6);
    assert!(!c.stuck);

    // 00:00 with 00:00 accepted; 00:00 with 06:00 rejected
    let midnight = make_timetable(0.0, 0.0, 60.0, 120.0, 180.0, &railway);
    assert_eq!(
        timetable_card(
            &TimetableSession {
                railway: &railway,
                mode: AppMode::Timetable,
                timetable: &midnight,
                issues: &[],
                selected_service_ref: Some("1A01"),
                selected_action_index: None,
                pending_pick_field: None,
                operate: base_op,
                progress: TimetableRunProgress::default(),
            },
            false,
        )
        .step,
        6
    );
    let mismatch = make_timetable(
        0.0,
        6.0 * 3600.0,
        6.0 * 3600.0 + 60.0,
        6.0 * 3600.0 + 120.0,
        6.0 * 3600.0 + 180.0,
        &railway,
    );
    assert_eq!(
        timetable_card(
            &TimetableSession {
                railway: &railway,
                mode: AppMode::Timetable,
                timetable: &mismatch,
                issues: &[],
                selected_service_ref: Some("1A01"),
                selected_action_index: None,
                pending_pick_field: None,
                operate: base_op,
                progress: TimetableRunProgress::default(),
            },
            false,
        )
        .step,
        1
    );

    // > 10 minutes after day start
    let late = make_timetable(
        6.0 * 3600.0,
        6.0 * 3600.0 + 11.0 * 60.0,
        6.0 * 3600.0 + 12.0 * 60.0,
        6.0 * 3600.0 + 13.0 * 60.0,
        6.0 * 3600.0 + 14.0 * 60.0,
        &railway,
    );
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &late,
            issues: &[],
            selected_service_ref: Some("1A01"),
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 3);
    assert!(c.text.contains("within ten minutes"));

    // Validation issue message
    let mut map = build_complete_practice_line(-4, 2, "Oakridge");
    set_speed(&mut map, -4, 5, 2, 100.0);
    let mut bad = tt;
    bad.services[0].train = None;
    let issues = validate_timetable(&bad, Some(&map));
    let first_err = issues
        .iter()
        .find(|i| i.severity == Severity::Error)
        .expect("error");
    let c = timetable_card(
        &TimetableSession {
            railway: &railway,
            mode: AppMode::Timetable,
            timetable: &bad,
            issues: &issues,
            selected_service_ref: Some("1A01"),
            selected_action_index: None,
            pending_pick_field: None,
            operate: base_op,
            progress: TimetableRunProgress::default(),
        },
        false,
    );
    assert_eq!(c.step, 6);
    assert!(c.text.contains(&first_err.message));

    // Paused, locked, cancel armed hints in operate mode
    let good = make_timetable(
        6.0 * 3600.0,
        6.0 * 3600.0,
        6.0 * 3600.0 + 60.0,
        6.0 * 3600.0 + 120.0,
        6.0 * 3600.0 + 180.0,
        &railway,
    );
    let mut paused_view = sim_view();
    paused_view.run = RunState::Paused;
    assert!(
        timetable_card(
            &TimetableSession {
                railway: &railway,
                mode: AppMode::Operate,
                timetable: &good,
                issues: &[],
                selected_service_ref: Some("1A01"),
                selected_action_index: None,
                pending_pick_field: None,
                operate: OperateSession {
                    view: Some(&paused_view),
                    status: SessionStatus::Ready,
                    cancel_armed: false,
                    show_summary: false,
                },
                progress: TimetableRunProgress::default(),
            },
            false,
        )
        .text
        .contains("The clock is paused")
    );

    let mut locked_view = sim_view();
    locked_view.run = RunState::Running;
    locked_view.locked_routes.push(LockedRouteView {
        id: "L1".to_owned(),
        segs: Vec::new(),
        release_at: 60.0,
    });
    assert!(
        timetable_card(
            &TimetableSession {
                railway: &railway,
                mode: AppMode::Operate,
                timetable: &good,
                issues: &[],
                selected_service_ref: Some("1A01"),
                selected_action_index: None,
                pending_pick_field: None,
                operate: OperateSession {
                    view: Some(&locked_view),
                    status: SessionStatus::Ready,
                    cancel_armed: false,
                    show_summary: false,
                },
                progress: TimetableRunProgress::default(),
            },
            false,
        )
        .text
        .contains("locked")
    );

    let cancel_view = sim_view();
    assert!(
        timetable_card(
            &TimetableSession {
                railway: &railway,
                mode: AppMode::Operate,
                timetable: &good,
                issues: &[],
                selected_service_ref: Some("1A01"),
                selected_action_index: None,
                pending_pick_field: None,
                operate: OperateSession {
                    view: Some(&cancel_view),
                    status: SessionStatus::Ready,
                    cancel_armed: true,
                    show_summary: false,
                },
                progress: TimetableRunProgress::default(),
            },
            false,
        )
        .text
        .contains("Turn off Cancel")
    );
}

// ---------------------------------------------------------------------------
// Pass two trains tutorial
// ---------------------------------------------------------------------------

#[test]
fn passing_loop_scenario_is_complete_and_not_offered_in_scenarios_list() {
    let (railway, timetable) =
        load_scenario(&PASSING_LOOP, PASSING_LOOP.default_timetable).expect("load");
    assert!(connectivity_report(&railway.map).complete);
    assert!(validate_timetable(&timetable.timetable, Some(&railway.map)).is_empty());
    assert!(!SCENARIOS.iter().any(|s| s.id == PASSING_LOOP.id));
}

#[test]
fn pass_reaches_every_step_in_order() {
    let (railway, timetable) =
        load_scenario(&PASSING_LOOP, PASSING_LOOP.default_timetable).expect("load");
    let mut h = SimHarness::new(&railway.map, (*timetable.timetable).clone(), LessonId::Pass);
    let west = cell(0, 0);
    let sig1 = cell(4, 0);
    let sig2 = cell(14, 1);
    let sig3 = cell(20, 0);
    let sig4 = cell(9, 0);
    let east = cell(24, 0);

    let mut titles = vec![h.card().title];
    h.runner.advance_next();
    titles.push(h.card().title);
    assert!(h.card().text.starts_with("Click Signal 1, then Signal 2"));

    h.set_route(sig1, sig2, RouteKind::Preferred);
    titles.push(h.card().title);
    assert!(h.card().text.starts_with("Click Signal 3, then Signal 4"));

    h.set_route(sig3, sig4, RouteKind::Preferred);
    titles.push(h.card().title);

    h.cmd(SimCommand::SetSpeed { speed: 4.0 });
    h.run_or_pause();
    titles.push(h.card().title);

    h.run_until(|s| s.card().step == 6, 360.0);
    titles.push(h.card().title);
    assert!(h.view.trains.iter().all(|t| t.arrived));
    assert!(h.card().text.contains("Click Signal 2, then the end"));

    h.set_route(sig2, east, RouteKind::Preferred);
    h.run_until(|s| s.card().text.contains("Click Signal 4"), 60.0);
    h.set_route(sig4, west, RouteKind::Preferred);
    h.run_until(|s| s.card().text.starts_with("Both routes are set"), 60.0);
    h.run_until(|s| s.card().step == 7, 360.0);
    titles.push(h.card().title);
    assert_eq!(h.view.counters.on_time_arrivals, 2.0);
    assert_eq!(h.view.counters.late_arrivals, 0.0);

    h.show_summary = true;
    titles.push(h.card().title);

    assert_eq!(
        titles,
        vec![
            "Two trains, one line",
            "Bring in the first train",
            "Bring in the second train",
            "Start the clock",
            "Watch them arrive",
            "Send both trains on",
            "See how you did",
            "That's it",
        ]
    );
    assert_eq!(titles.len(), PASS_STEPS);
}

#[test]
fn pass_handles_reverse_order_early_exit_route_and_short_route() {
    let (railway, timetable) =
        load_scenario(&PASSING_LOOP, PASSING_LOOP.default_timetable).expect("load");
    let mut h = SimHarness::new(&railway.map, (*timetable.timetable).clone(), LessonId::Pass);
    let sig1 = cell(4, 0);
    let sig2 = cell(14, 1);
    let east = cell(24, 0);

    // Route out before the other train is in
    h.set_route(sig2, east, RouteKind::Preferred);
    assert_eq!(h.card().step, 2);
    assert!(!h.card().stuck);
    assert!(
        h.card()
            .text
            .starts_with("A route leads out of the station")
    );
    h.cancel_armed = true;
    h.cancel_route(sig2, false);
    assert!(h.card().text.starts_with("Turn off Cancel (C) first"));
    h.cancel_armed = false;
    assert!(h.card().text.starts_with("Click Signal 1"));

    // Route stopping short
    h.set_route(sig1, cell(6, 0), RouteKind::Unrestricted);
    assert!(
        h.card()
            .text
            .starts_with("That route does not go from Signal 1")
    );
}

#[test]
fn pass_reports_stuck_for_crashed_missed_or_removed_train() {
    let mut view = sim_view();
    view.run = RunState::Running;
    view.trains.push(TrainView {
        headcode: "1T01".to_owned(),
        timetable_index: 2,
        ..train_view()
    });
    let session = OperateSession {
        view: Some(&view),
        status: SessionStatus::Ready,
        cancel_armed: false,
        show_summary: false,
    };
    assert!(pass_card(&PassProgress::default(), &session, false).stuck);

    let mut gone = sim_view();
    gone.run = RunState::Running;
    let progress = PassProgress {
        intro_read: true,
        passed: Vec::new(),
        seen: vec!["1T01".to_owned()],
    };
    let session_gone = OperateSession {
        view: Some(&gone),
        status: SessionStatus::Ready,
        cancel_armed: false,
        show_summary: false,
    };
    assert!(pass_card(&progress, &session_gone, false).stuck);

    let mut route_view = sim_view();
    route_view.routes.push(RouteView {
        id: "R1".to_owned(),
        kind: RouteKind::Preferred,
        segs: vec![seg(4, 0, 0.0, 1.0)],
    });
    let progress = note_pass(PassProgress::default(), None, Some(&route_view));
    assert!(progress.intro_read);
}

// ---------------------------------------------------------------------------
// Take control tutorial
// ---------------------------------------------------------------------------

fn choose_menu(h: &mut SimHarness, item_id: TrainMenuItemId) {
    let train = h.view.trains.first().expect("train").clone();
    let item = train_menu_items(&train, 3)
        .into_iter()
        .find(|i| i.id == item_id)
        .expect("menu item");
    assert!(item.enabled, "item {:?} not enabled", item_id);
    assert!(
        h.card().text.contains(&format!("choose {}", item.label)),
        "card '{}' did not mention '{}'",
        h.card().text,
        item.label
    );
    let cmd = match item_id {
        TrainMenuItemId::TakeControl => SimCommand::TakeControl { train_id: train.id },
        TrainMenuItemId::PassRed => SimCommand::PassRed { train_id: train.id },
        TrainMenuItemId::Stop => SimCommand::Stop { train_id: train.id },
        TrainMenuItemId::RestoreTimetable => SimCommand::RestoreTimetable { train_id: train.id },
        other => panic!("unexpected menu item {:?}", other),
    };
    h.cmd(cmd);
}

#[test]
fn control_reaches_every_step_in_order() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Control,
    );

    let mut titles = vec![h.card().title];
    h.runner.advance_next();
    titles.push(h.card().title);
    assert!(h.card().text.starts_with("Do not set a route"));

    h.cmd(SimCommand::SetSpeed { speed: 2.0 });
    h.run_or_pause();
    assert!(h.card().text.starts_with("1T01 is coming in"));

    h.run_until(|s| s.card().step == 3, 180.0);
    titles.push(h.card().title);
    choose_menu(&mut h, TrainMenuItemId::TakeControl);
    choose_menu(&mut h, TrainMenuItemId::PassRed);

    h.run_until(|s| s.card().step == 4, 120.0);
    titles.push(h.card().title);
    choose_menu(&mut h, TrainMenuItemId::Stop);
    h.run_until(
        |s| s.view.trains.first().is_some_and(|t| t.speed_kmh == 0.0),
        120.0,
    );
    choose_menu(&mut h, TrainMenuItemId::RestoreTimetable);
    titles.push(h.card().title);

    h.run_until(|s| s.card().step == 6, 240.0);
    titles.push(h.card().title);
    h.set_route(cell(12, 0), cell(15, 0), RouteKind::Preferred);
    h.run_until(|s| s.card().text.starts_with("The route is set"), 30.0);
    h.run_until(|s| s.card().step == 7, 360.0);
    titles.push(h.card().title);

    assert_eq!(
        titles,
        vec![
            "When a timetable is not enough",
            "Let the train stop",
            "Drive past the red signal",
            "Give the train back",
            "Watch the train call",
            "Let the train leave",
            "That's it",
        ]
    );
    assert_eq!(titles.len(), CONTROL_STEPS);
}

#[test]
fn control_warns_about_route_at_signal1_and_stuck_when_passed_on_route() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Control,
    );
    h.runner.advance_next();
    h.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    assert_eq!(h.card().step, 2);
    assert!(!h.card().stuck);
    assert!(h.card().text.starts_with("Signal 1 must stay red"));
    h.cancel_route(cell(4, 0), false);
    assert!(h.card().text.starts_with("Do not set a route"));

    h.set_route(cell(4, 0), cell(12, 0), RouteKind::Preferred);
    h.run_or_pause();
    h.run_until(|s| s.card().stuck, 180.0);
    assert!(h.card().text.contains("ran past Signal 1 on a route"));
    h.restart(&railway.map, (*timetable.timetable).clone());
    assert_eq!(h.card().step, 2);
    assert!(!h.card().stuck);
}

#[test]
fn control_reports_stuck_when_train_removed() {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).expect("load");
    let mut h = SimHarness::new(
        &railway.map,
        (*timetable.timetable).clone(),
        LessonId::Control,
    );
    h.run_or_pause();
    h.run_until(|s| s.card().step == 3, 180.0);
    let train_id = h.view.trains.first().expect("train").id;
    h.cmd(SimCommand::TakeControl { train_id });
    h.cmd(SimCommand::RemoveTrain { train_id });
    assert!(h.card().stuck);
}
