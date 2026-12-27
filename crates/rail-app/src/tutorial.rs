//! Interactive tutorial state bridging `rail-session::tutorials` and the window.

use std::sync::Arc;

use rail_core::enums::Platform;
use rail_core::map::RailMap;
use rail_core::timetable::Cell;
use rail_editor::editor::Editor;
use rail_editor::pieces::{Piece, PieceKind};
use rail_editor::timetable::{PickField as EditorPickField, TimetableEditor};
use rail_editor::tools::Tool;
use rail_editor::tools::direction::DirectionMode;
use rail_session::documents::problem_cells;
use rail_session::saves::AppMode;
use rail_session::session::{Session, SessionStatus};
use rail_session::tutorials::{
    BuildEditorSnapshot, BuildTool, LessonCard, LessonId, OperateSession, PickField,
    PracticeRailway, TimetableRunProgress, TimetableSession, TutorialRunner, practice_railway,
    read_practice_line,
};
use rail_sim::view_types::SimView;

/// why: room for the practice line to the right of the Add panel, which hides the left of the map.
pub const BUILD_ROOM: [Cell; 2] = [Cell { gx: -6, gy: 4 }, Cell { gx: 11, gy: -4 }];

/// The card ready for rendering, paired with the owning lesson metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTutorialCard {
    pub lesson: LessonId,
    pub total_steps: usize,
    pub finish_label: &'static str,
    pub card: LessonCard,
}

/// Holds the active interactive tutorial runner and the last view it observed.
#[derive(Debug, Clone, Default)]
pub struct TutorialController {
    runner: Option<TutorialRunner>,
    practice_railway: Option<PracticeRailway>,
    last_view: Option<Arc<SimView>>,
}

impl TutorialController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.runner.is_some()
    }

    pub fn active_lesson(&self) -> Option<LessonId> {
        self.runner.as_ref().map(TutorialRunner::lesson)
    }

    pub fn start(&mut self, lesson: LessonId, practice_railway: Option<PracticeRailway>) {
        self.runner = Some(TutorialRunner::new(lesson));
        self.practice_railway = practice_railway;
        self.last_view = None;
    }

    pub fn end(&mut self) {
        self.runner = None;
        self.practice_railway = None;
        self.last_view = None;
    }

    pub fn advance_next(&mut self) {
        if let Some(runner) = &mut self.runner {
            runner.advance_next();
        }
    }

    pub fn restart_progress(&mut self) {
        self.last_view = None;
        if let Some(runner) = &mut self.runner {
            runner.reset_progress(false);
        }
    }

    pub fn on_mode_change(&mut self, mode: AppMode) {
        let allowed = self.runner.as_ref().is_some_and(|r| r.allows_mode(mode));
        if !allowed {
            if self.runner.is_some() {
                self.end();
            }
            return;
        }
        if mode != AppMode::Operate {
            self.last_view = None;
        }
        if let Some(runner) = &mut self.runner {
            runner.on_mode_change(mode);
        }
    }

    pub fn on_editor_change(&mut self, editor: &Editor) {
        if let Some(runner) = &mut self.runner {
            runner.note_build_tracks(editor.map().total_track());
        }
    }

    pub fn on_session_view(&mut self, view: Option<Arc<SimView>>) {
        let Some(runner) = &mut self.runner else {
            return;
        };
        let changed = match (&self.last_view, &view) {
            (None, None) => false,
            (Some(before), Some(after)) => !Arc::ptr_eq(before, after) && before != after,
            _ => true,
        };
        if changed {
            runner.on_view_change(
                self.last_view.as_deref(),
                view.as_deref(),
                self.practice_railway.as_ref(),
            );
            self.last_view = view;
        }
    }

    pub fn card(
        &self,
        mode: AppMode,
        editor: &Editor,
        timetable: &TimetableEditor,
        session: Option<&Session>,
    ) -> Option<ActiveTutorialCard> {
        let runner = self.runner.as_ref()?;
        if !runner.allows_mode(mode) {
            return None;
        }
        let is_mac = crate::platform::IS_MAC;
        let operate = OperateSession {
            view: session.and_then(|s| s.view.as_deref()),
            status: session.map_or(SessionStatus::Idle, |s| s.status),
            cancel_armed: session.is_some_and(|s| s.cancel_armed),
            show_summary: session.is_some_and(|s| s.show_summary),
        };
        let lesson = runner.lesson();
        let card = match lesson {
            LessonId::Operate | LessonId::Pass | LessonId::Control => {
                runner.operate_card(&operate, is_mac)?
            }
            LessonId::Build => {
                let line = read_practice_line(editor.map());
                let snapshot = build_editor_snapshot(editor);
                runner.build_card(&line, &snapshot, is_mac)?
            }
            LessonId::Timetable => {
                let railway = self.practice_railway.as_ref()?;
                let tt_session = TimetableSession {
                    railway,
                    mode,
                    timetable: timetable.timetable(),
                    issues: timetable.issues(),
                    selected_service_ref: timetable.selected_ref(),
                    selected_action_index: timetable.selected_action(),
                    pending_pick_field: map_pick_field(timetable),
                    operate,
                    // why: `TutorialRunner::timetable_card` overrides this with its tracked progress.
                    progress: TimetableRunProgress::default(),
                };
                runner.timetable_card(&tt_session, is_mac)?
            }
        };
        Some(ActiveTutorialCard {
            lesson,
            total_steps: lesson.steps(),
            finish_label: lesson.finish_label(),
            card,
        })
    }
}

fn map_build_tool(tool: Tool) -> BuildTool {
    match tool {
        Tool::Select => BuildTool::Select,
        Tool::Add => BuildTool::Add,
        Tool::Text => BuildTool::Text,
        Tool::Link => BuildTool::Link,
        Tool::Section => BuildTool::Section,
        Tool::Direction => BuildTool::Direction,
    }
}

fn piece_kind_code(kind: PieceKind) -> &'static str {
    match kind {
        PieceKind::Track(kind) => kind.as_str(),
        PieceKind::NamedLocation => "namedLocation",
        PieceKind::Concourse => "concourse",
        PieceKind::Parapet => "parapet",
        PieceKind::Platform => "platform",
        PieceKind::LevelCrossing => "levelCrossing",
    }
}

fn piece_subtype_code(piece: Piece) -> &'static str {
    match piece {
        Piece::Track(subtype, _) => subtype.as_str(),
        Piece::NamedLocation => "NAMEDLOCATION_SET",
        Piece::Concourse => "CONCOURSE_SET",
        Piece::Parapet(parapet) => parapet.as_str(),
        Piece::Platform(side) => match side {
            Platform::Left => "PLATFORM_LEFT_SET",
            Platform::Right => "PLATFORM_RIGHT_SET",
            Platform::Up => "PLATFORM_UP_SET",
            Platform::Down => "PLATFORM_DOWN_SET",
        },
        Piece::LevelCrossing => "LEVELCROSSING",
    }
}

fn first_connectivity_issue_cell(editor: &Editor) -> Option<Cell> {
    problem_cells(editor.map(), editor.report())
        .first()
        .copied()
}

pub fn build_editor_snapshot<'a>(editor: &'a Editor) -> BuildEditorSnapshot<'a> {
    let selected_kind = editor
        .palette
        .or_else(|| editor.piece.map(Piece::kind))
        .map(piece_kind_code);
    let selected_subtype = editor.piece.map(piece_subtype_code);
    BuildEditorSnapshot {
        tool: map_build_tool(editor.tool()),
        selected_kind,
        selected_subtype,
        section_start: editor.section.start.is_some(),
        section_has_tracks: !editor.section.cells.is_empty(),
        direction_start: editor.direction.start.is_some(),
        direction_erase: editor.direction.mode == DirectionMode::Erase,
        total_tracks: editor.map().total_track(),
        connectivity: Some(editor.report().as_ref()),
        first_issue: first_connectivity_issue_cell(editor),
    }
}

pub fn map_pick_field(timetable: &TimetableEditor) -> Option<PickField> {
    timetable.pending_cell_pick().map(|pick| match pick.field {
        EditorPickField::Rear => PickField::Rear,
        EditorPickField::Front => PickField::Front,
        EditorPickField::Exit => PickField::Exit,
    })
}

pub fn read_current_practice_railway(map: &RailMap) -> Option<PracticeRailway> {
    practice_railway(&read_practice_line(map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rail_core::elements::{Font, Text};
    use rail_core::enums::{ExitType, SignalType, StraightType};
    use rail_core::map::NamedRef;
    use rail_core::track::{SignalAspect, Subtype, TrackData};
    use rail_editor::timetable::PendingCellPick;
    use rail_session::engine_thread::EngineLink;
    use rail_session::messages::{SessionSource, ToEngine};
    use rail_session::tutorials::{
        BUILD_STEPS, CONTROL_STEPS, PASS_STEPS, TIMETABLE_STEPS, TUTORIAL_STEPS, build_card,
    };
    use rail_sim::types::{Counters, RunState, ScoringBasis};
    use rail_sim::view_types::SimView;

    struct NoopLink;

    impl EngineLink for NoopLink {
        fn send(&self, _message: ToEngine) {}
    }

    fn dummy_session() -> Session {
        let map = Arc::new(RailMap::new());
        let timetable = Arc::new(rail_core::timetable::create_empty_timetable(0.0));
        let source = SessionSource {
            map,
            timetable,
            snapshot: None,
        };
        Session::open(source, 1, Box::new(|_, _| Box::new(NoopLink)))
    }

    fn sample_view(run: RunState, time: f64) -> SimView {
        SimView {
            time,
            run,
            speed: 1.0,
            message: None,
            signals: Vec::new(),
            points: Vec::new(),
            level_crossings: Vec::new(),
            routes: Vec::new(),
            locked_routes: Vec::new(),
            pending_route: None,
            trains: Vec::new(),
            arrivals: Vec::new(),
            upcoming: Vec::new(),
            actions_due: Vec::new(),
            counters: Counters::default(),
            scoring: ScoringBasis::default(),
            disruptions: rail_sim::view_types::DisruptionsView {
                delays: rail_sim::disruptions::DisruptionLevel::None,
                train_failure_hours: 0.0,
                failures: rail_sim::disruptions::DisruptionLevel::None,
            },
            failures: Vec::new(),
        }
    }

    fn build_complete_practice_map() -> RailMap {
        let mut map = RailMap::new();
        map.set_image_size(1.0);
        map.add_track(
            TrackData::Exit {
                subtype: ExitType::ExitLeft,
            },
            0,
            0,
        )
        .expect("west exit");
        for gx in [1, 3, 4, 5, 6, 8] {
            map.add_track(
                TrackData::Straight {
                    subtype: StraightType::StraightH,
                    platform1: false,
                    platform2: false,
                    level_crossing: false,
                },
                gx,
                0,
            )
            .expect("straight");
        }
        for gx in [2, 7] {
            map.add_track(
                TrackData::Signal {
                    subtype: SignalType::SignalRight,
                    aspect: 3,
                    platform1: false,
                    platform2: false,
                },
                gx,
                0,
            )
            .expect("signal");
        }
        map.add_track(
            TrackData::Exit {
                subtype: ExitType::ExitRight,
            },
            9,
            0,
        )
        .expect("east exit");
        for gx in [4, 5] {
            let id = map.track_id_at(gx, 0).expect("track");
            map.set_platform1(id, true);
            let text_id = map.add_text(Text::new(
                f64::from(gx),
                0.0,
                "Elmfield",
                Font::new("sans-serif", 12.0),
            ));
            map.set_name(NamedRef::Track(id), Some(text_id));
        }
        for gx in 0..=9 {
            let id = map.track_id_at(gx, 0).expect("track");
            map.set_main_speed(id, 100.0);
            map.add_preferred_direction(id, 3, 5);
        }
        map
    }

    #[test]
    fn build_editor_snapshot_maps_all_tutorial_pieces() {
        let cases = [
            (
                Piece::Track(Subtype::Exit(ExitType::ExitLeft), SignalAspect::FourAspect),
                "exit",
                "EXITLEFT",
            ),
            (
                Piece::Track(Subtype::Exit(ExitType::ExitRight), SignalAspect::FourAspect),
                "exit",
                "EXITRIGHT",
            ),
            (
                Piece::Track(
                    Subtype::Straight(StraightType::StraightH),
                    SignalAspect::FourAspect,
                ),
                "straight",
                "STRAIGHTH",
            ),
            (
                Piece::Track(
                    Subtype::Signal(SignalType::SignalRight),
                    SignalAspect::ThreeAspect,
                ),
                "signal",
                "SIGNALRIGHT",
            ),
            (Piece::Platform(Platform::Up), "platform", "PLATFORM_UP_SET"),
            (
                Piece::Platform(Platform::Down),
                "platform",
                "PLATFORM_DOWN_SET",
            ),
            (
                Piece::Platform(Platform::Left),
                "platform",
                "PLATFORM_LEFT_SET",
            ),
            (
                Piece::Platform(Platform::Right),
                "platform",
                "PLATFORM_RIGHT_SET",
            ),
            (Piece::NamedLocation, "namedLocation", "NAMEDLOCATION_SET"),
            (Piece::Concourse, "concourse", "CONCOURSE_SET"),
            (Piece::LevelCrossing, "levelCrossing", "LEVELCROSSING"),
        ];
        let mut editor = Editor::default();
        editor.set_tool(Tool::Add);
        for (piece, expected_kind, expected_subtype) in cases {
            editor.choose_piece(piece);
            let snapshot = build_editor_snapshot(&editor);
            assert_eq!(snapshot.tool, BuildTool::Add);
            assert_eq!(snapshot.selected_kind, Some(expected_kind));
            assert_eq!(snapshot.selected_subtype, Some(expected_subtype));
        }
    }

    #[test]
    fn build_card_recognizes_each_selected_tutorial_piece() {
        let mut editor = Editor::default();
        editor.set_tool(Tool::Add);

        // Step 2: west exit
        editor.choose_piece(Piece::Track(
            Subtype::Exit(ExitType::ExitLeft),
            SignalAspect::FourAspect,
        ));
        let line = read_practice_line(editor.map());
        let card = build_card(
            &rail_session::tutorials::BuildSession {
                intro_read: true,
                line: &line,
                editor: &build_editor_snapshot(&editor),
            },
            false,
        );
        assert_eq!(card.step, 2);
        assert!(card.text.starts_with("Trains come in here. Click "));

        // Place west exit, select straight
        let mut map = RailMap::new();
        map.set_image_size(1.0);
        map.add_track(
            TrackData::Exit {
                subtype: ExitType::ExitLeft,
            },
            0,
            0,
        )
        .expect("west exit");
        editor.load(Arc::new(map.clone()));
        editor.set_tool(Tool::Add);
        editor.choose_piece(Piece::Track(
            Subtype::Straight(StraightType::StraightH),
            SignalAspect::FourAspect,
        ));
        let line = read_practice_line(editor.map());
        let card = build_card(
            &rail_session::tutorials::BuildSession {
                intro_read: true,
                line: &line,
                editor: &build_editor_snapshot(&editor),
            },
            false,
        );
        assert!(
            card.text
                .starts_with("Next, one piece of straight track. Click ")
        );

        // Place straight, select signal
        map.add_track(
            TrackData::Straight {
                subtype: StraightType::StraightH,
                platform1: false,
                platform2: false,
                level_crossing: false,
            },
            1,
            0,
        )
        .expect("straight");
        editor.load(Arc::new(map.clone()));
        editor.set_tool(Tool::Add);
        editor.choose_piece(Piece::Track(
            Subtype::Signal(SignalType::SignalRight),
            SignalAspect::ThreeAspect,
        ));
        let line = read_practice_line(editor.map());
        let card = build_card(
            &rail_session::tutorials::BuildSession {
                intro_read: true,
                line: &line,
                editor: &build_editor_snapshot(&editor),
            },
            false,
        );
        assert!(card.text.contains("Click the next square to the right."));

        // Place up to east exit, select platform
        for gx in [3, 4, 5, 6, 8] {
            map.add_track(
                TrackData::Straight {
                    subtype: StraightType::StraightH,
                    platform1: false,
                    platform2: false,
                    level_crossing: false,
                },
                gx,
                0,
            )
            .expect("straight");
        }
        for gx in [2, 7] {
            map.add_track(
                TrackData::Signal {
                    subtype: SignalType::SignalRight,
                    aspect: 3,
                    platform1: false,
                    platform2: false,
                },
                gx,
                0,
            )
            .expect("signal");
        }
        editor.load(Arc::new(map.clone()));
        editor.set_tool(Tool::Add);
        editor.choose_piece(Piece::Track(
            Subtype::Exit(ExitType::ExitRight),
            SignalAspect::FourAspect,
        ));
        let line = read_practice_line(editor.map());
        let card = build_card(
            &rail_session::tutorials::BuildSession {
                intro_read: true,
                line: &line,
                editor: &build_editor_snapshot(&editor),
            },
            false,
        );
        assert_eq!(card.step, 4);
        assert!(card.text.starts_with("Trains leave here. Click "));

        map.add_track(
            TrackData::Exit {
                subtype: ExitType::ExitRight,
            },
            9,
            0,
        )
        .expect("east exit");
        editor.load(Arc::new(map));
        editor.set_tool(Tool::Add);
        editor.choose_piece(Piece::Platform(Platform::Up));
        let line = read_practice_line(editor.map());
        let card = build_card(
            &rail_session::tutorials::BuildSession {
                intro_read: true,
                line: &line,
                editor: &build_editor_snapshot(&editor),
            },
            false,
        );
        assert_eq!(card.step, 5);
        assert!(card.text.contains("Click one of the middle two straights"));
    }

    #[test]
    fn build_editor_snapshot_maps_tools_flags_and_first_issue() {
        let mut map = RailMap::new();
        map.set_image_size(1.0);
        map.add_track(
            TrackData::Straight {
                subtype: StraightType::StraightH,
                platform1: false,
                platform2: false,
                level_crossing: false,
            },
            3,
            -2,
        )
        .expect("track");
        let mut editor = Editor::new(Arc::new(map));

        let snap = build_editor_snapshot(&editor);
        assert_eq!(snap.tool, BuildTool::Select);
        assert_eq!(snap.total_tracks, 1);
        assert!(snap.connectivity.is_some());
        assert_eq!(snap.first_issue, Some(Cell { gx: 3, gy: -2 }));

        editor.set_tool(Tool::Text);
        assert_eq!(build_editor_snapshot(&editor).tool, BuildTool::Text);
        editor.set_tool(Tool::Link);
        assert_eq!(build_editor_snapshot(&editor).tool, BuildTool::Link);
        editor.set_tool(Tool::Section);
        assert_eq!(build_editor_snapshot(&editor).tool, BuildTool::Section);
        editor.section.start = Some(Cell { gx: 3, gy: -2 });
        assert!(build_editor_snapshot(&editor).section_start);
        assert!(!build_editor_snapshot(&editor).section_has_tracks);
        editor.section.cells.push(Cell { gx: 3, gy: -2 });
        assert!(build_editor_snapshot(&editor).section_has_tracks);

        // Direction tool requires a connected map.
        let connected = build_complete_practice_map();
        editor.load(Arc::new(connected));
        editor.set_tool(Tool::Direction);
        let dir_snap = build_editor_snapshot(&editor);
        assert_eq!(dir_snap.tool, BuildTool::Direction);
        assert!(!dir_snap.direction_start);
        assert!(!dir_snap.direction_erase);
        assert_eq!(dir_snap.first_issue, None);
        editor.direction.start = Some(Cell { gx: 0, gy: 0 });
        editor.set_direction_mode(DirectionMode::Erase);
        let erase_snap = build_editor_snapshot(&editor);
        assert!(!erase_snap.direction_start);
        assert!(erase_snap.direction_erase);
    }

    #[test]
    fn map_pick_field_converts_all_variants() {
        let mut tt = TimetableEditor::default();
        assert_eq!(map_pick_field(&tt), None);
        for (editor_field, expected) in [
            (EditorPickField::Rear, PickField::Rear),
            (EditorPickField::Front, PickField::Front),
            (EditorPickField::Exit, PickField::Exit),
        ] {
            tt.begin_cell_pick(PendingCellPick {
                service_ref: "1A01".to_owned(),
                action_index: 0,
                field: editor_field,
                exit_index: None,
            });
            assert_eq!(map_pick_field(&tt), Some(expected));
        }
    }

    #[test]
    fn controller_lifecycle_across_all_lessons_and_mode_switches() {
        let mut controller = TutorialController::new();
        let mut editor = Editor::default();
        let timetable = TimetableEditor::default();
        let session = dummy_session();

        assert!(!controller.is_active());
        assert_eq!(controller.active_lesson(), None);
        assert!(
            controller
                .card(AppMode::Operate, &editor, &timetable, Some(&session))
                .is_none()
        );

        // Operate
        controller.start(LessonId::Operate, None);
        assert!(controller.is_active());
        assert_eq!(controller.active_lesson(), Some(LessonId::Operate));
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("operate card");
        assert_eq!(card.total_steps, TUTORIAL_STEPS);
        assert_eq!(card.card.step, 1);
        controller.advance_next();
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("operate card step 2");
        assert_eq!(card.card.step, 2);
        controller.restart_progress();
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("operate card reset");
        assert_eq!(card.card.step, 1);
        controller.on_mode_change(AppMode::Railway);
        assert!(!controller.is_active());

        // Build
        controller.start(LessonId::Build, None);
        let card = controller
            .card(AppMode::Railway, &editor, &timetable, None)
            .expect("build card");
        assert_eq!(card.total_steps, BUILD_STEPS);
        assert_eq!(card.card.step, 1);
        let map = build_complete_practice_map();
        editor.load(Arc::new(map.clone()));
        controller.on_editor_change(&editor);
        let card = controller
            .card(AppMode::Railway, &editor, &timetable, None)
            .expect("build complete card");
        assert_eq!(card.card.step, BUILD_STEPS);
        controller.on_mode_change(AppMode::Timetable);
        assert!(!controller.is_active());

        // Timetable (allows both Timetable and Operate modes)
        let railway = read_current_practice_railway(&map).expect("practice railway");
        controller.start(LessonId::Timetable, Some(railway));
        let card = controller
            .card(AppMode::Timetable, &editor, &timetable, None)
            .expect("timetable card");
        assert_eq!(card.total_steps, TIMETABLE_STEPS);
        controller.on_mode_change(AppMode::Operate);
        assert!(controller.is_active());
        controller.on_mode_change(AppMode::Timetable);
        assert!(controller.is_active());
        controller.on_mode_change(AppMode::Railway);
        assert!(!controller.is_active());

        // Pass
        controller.start(LessonId::Pass, None);
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("pass card");
        assert_eq!(card.total_steps, PASS_STEPS);
        controller.end();
        assert!(!controller.is_active());

        // Control
        controller.start(LessonId::Control, None);
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("control card");
        assert_eq!(card.total_steps, CONTROL_STEPS);
        controller.on_session_view(Some(Arc::new(sample_view(RunState::Running, 10.0))));
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("control card after view");
        assert_eq!(card.card.step, 2);
        controller.on_session_view(None);
        controller.end();
        assert!(!controller.is_active());
    }

    #[test]
    fn on_session_view_advances_and_ignores_identical_views() {
        let mut controller = TutorialController::new();
        let editor = Editor::default();
        let timetable = TimetableEditor::default();
        let mut session = dummy_session();

        controller.start(LessonId::Operate, None);
        let v1 = Arc::new(sample_view(RunState::Prestart, 0.0));
        session.view = Some(Arc::clone(&v1));
        controller.on_session_view(Some(Arc::clone(&v1)));
        // Same pointer should be ignored without panicking or changing state.
        controller.on_session_view(Some(v1));
        // Distinct pointer with equal content should also be a no-op.
        controller.on_session_view(Some(Arc::new(sample_view(RunState::Prestart, 0.0))));
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("card");
        assert_eq!(card.card.step, 1);

        // Running view advances past intro.
        let v2 = Arc::new(sample_view(RunState::Running, 1.0));
        session.view = Some(Arc::clone(&v2));
        controller.on_session_view(Some(v2));
        let card = controller
            .card(AppMode::Operate, &editor, &timetable, Some(&session))
            .expect("card");
        assert_eq!(card.card.step, 2);
    }
}
