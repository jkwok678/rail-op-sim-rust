//! Interactive tutorial orchestration wired into the shell.

use std::sync::Arc;

use gpui_kit::{prelude::*, *};
use rail_core::map::RailMap;
use rail_session::{
    documents::{DocumentFileFormat, PASSING_LOOP, TUTORIAL, load_scenario},
    saves::AppMode,
    tutorials::{LessonId, PracticeRailway},
};

use super::{
    NEW_RAILWAY_NAME, RailwayDocument, Shell,
    flow::{Ask, NewTimetable, Opened, Railway},
};
use crate::{
    panels::tutorial_card::{TutorialCardActions, tutorial_card},
    tutorial::{BUILD_ROOM, read_current_practice_railway},
};

/// How a newly opened document set should start a tutorial once applied.
#[derive(Debug, Clone)]
pub(super) enum TutorialStart {
    Lesson(LessonId),
    Build,
    TimetableFromRailway,
}

impl Shell {
    /// Starts one of the five interactive tutorials, confirming before replacing work at stake.
    pub fn start_tutorial(
        &mut self,
        lesson: LessonId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let save_format = self.app.read(cx).settings().save_format;
        let ask = Ask::Replace {
            title: format!("Start the \u{201c}{}\u{201d} tutorial?", lesson.title()),
            confirm: "Replace and start",
        };
        let opened = match lesson {
            LessonId::Operate | LessonId::Control => {
                match load_scenario(&TUTORIAL, TUTORIAL.default_timetable) {
                    Ok((railway, timetable)) => Opened {
                        ask,
                        session_lost: false,
                        railway: Some(Railway {
                            map: railway.map,
                            document: RailwayDocument {
                                name: railway.name,
                                format: railway.format,
                                path: None,
                            },
                        }),
                        timetable: Some(NewTimetable {
                            timetable: timetable.timetable,
                            document: super::TimetableDocument {
                                format: timetable.format,
                                path: None,
                            },
                        }),
                        mode: AppMode::Operate,
                        snapshot: None,
                        from_files: false,
                        import_notice: None,
                        start_tutorial: Some(TutorialStart::Lesson(lesson)),
                    },
                    Err(error) => {
                        self.set_problem(Some(error.to_string().into()), cx);
                        return;
                    }
                }
            }
            LessonId::Pass => match load_scenario(&PASSING_LOOP, PASSING_LOOP.default_timetable) {
                Ok((railway, timetable)) => Opened {
                    ask,
                    session_lost: false,
                    railway: Some(Railway {
                        map: railway.map,
                        document: RailwayDocument {
                            name: railway.name,
                            format: railway.format,
                            path: None,
                        },
                    }),
                    timetable: Some(NewTimetable {
                        timetable: timetable.timetable,
                        document: super::TimetableDocument {
                            format: timetable.format,
                            path: None,
                        },
                    }),
                    mode: AppMode::Operate,
                    snapshot: None,
                    from_files: false,
                    import_notice: None,
                    start_tutorial: Some(TutorialStart::Lesson(LessonId::Pass)),
                },
                Err(error) => {
                    self.set_problem(Some(error.to_string().into()), cx);
                    return;
                }
            },
            LessonId::Build => Opened {
                ask,
                session_lost: false,
                railway: Some(Railway {
                    map: Arc::new(RailMap::new()),
                    document: RailwayDocument {
                        name: NEW_RAILWAY_NAME.to_owned(),
                        format: save_format,
                        path: None,
                    },
                }),
                timetable: Some(NewTimetable::empty(save_format)),
                mode: AppMode::Railway,
                snapshot: None,
                from_files: false,
                import_notice: None,
                start_tutorial: Some(TutorialStart::Build),
            },
            LessonId::Timetable => match load_scenario(&TUTORIAL, TUTORIAL.default_timetable) {
                Ok((railway, _)) => Opened {
                    ask,
                    session_lost: false,
                    railway: Some(Railway {
                        map: railway.map,
                        document: RailwayDocument {
                            name: railway.name,
                            format: DocumentFileFormat::Yaml,
                            path: None,
                        },
                    }),
                    timetable: Some(NewTimetable::empty(save_format)),
                    mode: AppMode::Timetable,
                    snapshot: None,
                    from_files: false,
                    import_notice: None,
                    start_tutorial: Some(TutorialStart::TimetableFromRailway),
                },
                Err(error) => {
                    self.set_problem(Some(error.to_string().into()), cx);
                    return;
                }
            },
        };
        self.show(opened, window, cx);
    }

    pub(super) fn activate_tutorial(&mut self, start: TutorialStart, cx: &mut Context<Self>) {
        match start {
            TutorialStart::Lesson(lesson) => {
                self.tutorial.start(lesson, None);
            }
            TutorialStart::Build => {
                self.tutorial.start(LessonId::Build, None);
                self.map
                    .update(cx, |map, cx| map.frame_cells(&BUILD_ROOM, cx));
            }
            TutorialStart::TimetableFromRailway => {
                let railway =
                    read_current_practice_railway(self.app.read(cx).editor().read(cx).map());
                self.tutorial.start(LessonId::Timetable, railway);
            }
        }
    }

    fn continue_to_timetable_tutorial(
        &mut self,
        railway: PracticeRailway,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.refusal(AppMode::Timetable, cx).is_some() {
            self.start_tutorial(LessonId::Timetable, window, cx);
            return;
        }
        self.enter(AppMode::Timetable, None, window, cx);
        self.tutorial.start(LessonId::Timetable, Some(railway));
        // why: the user may have built their line anywhere on the grid, so frame the railway itself.
        self.map.update(cx, crate::map_view::MapView::fit_to_view);
        cx.notify();
    }

    pub(super) fn finish_tutorial(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lesson) = self.tutorial.active_lesson() else {
            return;
        };
        let built = (lesson == LessonId::Build)
            .then(|| read_current_practice_railway(self.app.read(cx).editor().read(cx).map()))
            .flatten();
        self.tutorial.end();
        match lesson {
            LessonId::Operate => self.start_tutorial(LessonId::Build, window, cx),
            LessonId::Build => match built {
                Some(railway) => self.continue_to_timetable_tutorial(railway, window, cx),
                None => self.start_tutorial(LessonId::Timetable, window, cx),
            },
            LessonId::Timetable => self.start_tutorial(LessonId::Pass, window, cx),
            LessonId::Pass => self.start_tutorial(LessonId::Control, window, cx),
            LessonId::Control => {
                self.app.update(cx, |app, cx| app.show_home(cx));
            }
        }
        cx.notify();
    }

    pub(super) fn restart_tutorial(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lesson) = self.tutorial.active_lesson() else {
            return;
        };
        match lesson {
            LessonId::Build => self.start_tutorial(LessonId::Build, window, cx),
            LessonId::Timetable => {
                if self.app.read(cx).mode() == AppMode::Operate {
                    self.end_session(cx);
                    self.start_session(None, window, cx);
                }
                self.tutorial.restart_progress();
                cx.notify();
            }
            LessonId::Operate | LessonId::Pass | LessonId::Control => {
                self.end_session(cx);
                self.start_session(None, window, cx);
                self.tutorial.restart_progress();
                cx.notify();
            }
        }
    }

    pub(super) fn end_tutorial(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tutorial.end();
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn render_tutorial_card(
        &self,
        mode: AppMode,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let app = self.app.read(cx);
        let editor = app.editor().read(cx);
        let timetable = app.timetable().read(cx);
        let session = app.session().map(|session| session.read(cx));
        let active = self.tutorial.card(mode, editor, timetable, session)?;
        let actions = TutorialCardActions {
            on_next: Box::new(cx.listener(|this, _, _, cx| {
                this.tutorial.advance_next();
                cx.notify();
            })),
            on_finish: Box::new(cx.listener(|this, _, window, cx| {
                this.finish_tutorial(window, cx);
            })),
            on_restart: Box::new(cx.listener(|this, _, window, cx| {
                this.restart_tutorial(window, cx);
            })),
            on_end: Box::new(cx.listener(|this, _, window, cx| {
                this.end_tutorial(window, cx);
            })),
        };
        Some(tutorial_card(&active, mode, window, actions, cx))
    }
}
