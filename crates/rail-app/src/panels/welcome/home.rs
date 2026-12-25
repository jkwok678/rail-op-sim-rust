//! What the app opens with: the session to resume, the scenarios and the player's own files.

use std::path::PathBuf;

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
        select::Select,
        spinner::Spinner,
    },
    prelude::*,
    *,
};
use rail_core::timetable::format_sim_time;
use rail_session::{
    documents::{SCENARIOS, Scenario, open_railway, open_timetable},
    saves::{OpenedSave, saved_at},
    tutorials::LessonId,
};

use super::{Welcome, backdrop, card, line};
use crate::{
    railos_import::{
        convert_railos_files, is_railos_image_path, is_railos_path, read_railos_source_files,
    },
    railway::Source,
    shell::AppModel,
};

const TITLE: &str = "Rail Ops Sim";
const DESCRIPTION: &str = "Pick a ready-made railway, or open your own railway and timetable.";
const TUTORIALS_TITLE: &str = "Tutorials";
const TUTORIALS_DESCRIPTION: &str =
    "A few minutes each, best done in order. Every step waits until you have done it.";
const UPLOAD_DESCRIPTION: &str = "A saved railway and timetable (.json or .yaml), or a RailOS .rly and .ttb. Pick any images a .rly uses along with it.";
const REPLACES: &str =
    "Loading something new replaces the work you can resume. You will be asked first.";

/// The player's own two files, as far as they have been picked.
#[derive(Default)]
pub(super) struct Upload {
    railway: Option<(Vec<PathBuf>, String)>,
    timetable: Option<(PathBuf, String)>,
    reading: Option<Task<()>>,
}

#[derive(Clone, Copy)]
enum Kind {
    Railway,
    Timetable,
}

fn resume_text(save: &OpenedSave) -> String {
    let clock = save.operate.as_ref().map_or_else(String::new, |snapshot| {
        format!(" at {}", format_sim_time(snapshot.state.time, true))
    });
    format!(
        "{} \u{b7} {}{clock} \u{b7} saved {}",
        save.documents.name,
        save.record.mode.activity(),
        saved_at(save.record.updated_at)
    )
}

impl Welcome {
    fn clear_problem(&mut self, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.set_problem(None, cx));
    }

    fn play(&mut self, at: usize, scenario: &'static Scenario, cx: &mut Context<Self>) {
        let chosen = self
            .timetables
            .get(at)
            .and_then(|state| state.read(cx).selected_index(cx))
            .and_then(|index| scenario.timetables.get(index.row));
        let timetable = chosen.map_or(scenario.default_timetable, |t| t.id);
        self.clear_problem(cx);
        self.app.update(cx, |app, cx| {
            app.open(
                Source::Scenario {
                    scenario,
                    timetable,
                },
                cx,
            );
        });
    }

    /// why: each file is read as soon as it is picked, so a bad one is named before Operate is pressed.
    fn pick(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.clear_problem(cx);
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            // why: a RailOS .rly railway can be picked together with its background pictures.
            multiple: matches!(kind, Kind::Railway),
            prompt: None,
        });
        self.upload.reading = Some(cx.spawn(async move |this, cx| {
            let picked = match paths.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => Some(Ok(paths)),
                Ok(Err(error)) => Some(Err(error.to_string())),
                Ok(Ok(Some(_))) | Ok(Ok(None)) | Err(_) => None,
            };
            let Some(picked) = picked else { return };
            let read = match picked {
                Ok(mut paths) => {
                    cx.background_spawn(async move {
                        match kind {
                            Kind::Railway => {
                                let railos = paths
                                    .iter()
                                    .any(|path| is_railos_path(path) || is_railos_image_path(path));
                                if railos || paths.len() > 1 {
                                    let files = read_railos_source_files(&paths)?;
                                    let imported = convert_railos_files(&files)?;
                                    let railway = imported.railway.ok_or_else(|| {
                                        "Pick a railway file (.json, .yaml, or .rly).".to_owned()
                                    })?;
                                    let image_count = paths
                                        .iter()
                                        .filter(|path| is_railos_image_path(path))
                                        .count();
                                    let label = match image_count {
                                        0 => railway.name,
                                        1 => format!("{} (+1 image)", railway.name),
                                        count => format!("{} (+{count} images)", railway.name),
                                    };
                                    Ok((paths, label))
                                } else {
                                    let Some(path) = paths.pop() else {
                                        return Err("Pick a railway file.".to_owned());
                                    };
                                    let file =
                                        open_railway(&path).map_err(|error| error.to_string())?;
                                    Ok((vec![path], file.name))
                                }
                            }
                            Kind::Timetable => {
                                let Some(path) = paths.pop() else {
                                    return Err("Pick a timetable file.".to_owned());
                                };
                                if is_railos_path(&path) {
                                    let files =
                                        read_railos_source_files(std::slice::from_ref(&path))?;
                                    let imported = convert_railos_files(&files)?;
                                    let timetable = imported.timetable.ok_or_else(|| {
                                        "Pick a timetable file (.json, .yaml, or .ttb).".to_owned()
                                    })?;
                                    Ok((vec![path], timetable.name))
                                } else {
                                    let file =
                                        open_timetable(&path).map_err(|error| error.to_string())?;
                                    Ok((vec![path], file.name))
                                }
                            }
                        }
                    })
                    .await
                }
                Err(error) => Err(error),
            };
            // why: this fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                match read {
                    Ok((paths, label)) => match kind {
                        Kind::Railway => this.upload.railway = Some((paths, label)),
                        Kind::Timetable => {
                            if let Some(path) = paths.into_iter().next() {
                                this.upload.timetable = Some((path, label));
                            }
                        }
                    },
                    Err(error) => {
                        this.app
                            .update(cx, |app, cx| app.set_problem(Some(error.into()), cx));
                    }
                }
                cx.notify();
            });
        }));
    }

    fn operate_uploaded(&mut self, cx: &mut Context<Self>) {
        let (Some((railway_paths, _)), Some((timetable, _))) =
            (&self.upload.railway, &self.upload.timetable)
        else {
            return;
        };
        let mut files = railway_paths.clone();
        files.push(timetable.clone());
        let source = Source::Files(files);
        self.clear_problem(cx);
        self.app.update(cx, |app, cx| app.open(source, cx));
    }

    fn resume_card(&self, save: &OpenedSave, cx: &mut Context<Self>) -> Div {
        let text = resume_text(save);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().primary.opacity(0.4))
            .bg(cx.theme().primary.opacity(0.05))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .gap_2()
                    .child(Icon::new(Lucide::RotateCcw).size_5().flex_none())
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("Resume where you left off"),
                            )
                            .child(
                                line("resume-text", text)
                                    .truncate()
                                    .text_color(cx.theme().muted_foreground)
                                    .test_support(),
                            ),
                    ),
            )
            .child(
                Button::new("resume")
                    .flex_none()
                    .primary()
                    .small()
                    .label("Resume")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clear_problem(cx);
                        this.app.update(cx, |app, cx| app.resume_last(cx));
                    })),
            )
    }

    fn new_card(
        &self,
        (title, description): (&'static str, &'static str),
        (id, label, icon): (&'static str, &'static str, Lucide),
        start: fn(&mut AppModel, &mut Context<AppModel>),
        cx: &mut Context<Self>,
    ) -> Div {
        let booted = self.booted(cx);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(description),
                    ),
            )
            .child(
                Button::new(id)
                    .outline()
                    .small()
                    .icon(icon)
                    .label(label)
                    .disabled(!booted)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.clear_problem(cx);
                        this.app.update(cx, start);
                    })),
            )
    }

    fn scenario_card(&self, at: usize, scenario: &'static Scenario, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let booted = self.booted(cx);
        let select = self
            .timetables
            .get(at)
            .map(|state| Select::new(state).small().disabled(!booted));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(scenario.name),
                    )
                    .child(div().text_color(muted).child(scenario.description))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(muted)
                            .child(scenario.credit),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_color(muted).child("Timetable"))
                    .child(div().flex_1().min_w_0().children(select))
                    .child(
                        Button::new(SharedString::from(format!("play-{}", scenario.id)))
                            .primary()
                            .small()
                            .icon(Lucide::Play)
                            .label("Play")
                            .disabled(!booted)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.play(at, scenario, cx);
                            })),
                    ),
            )
    }

    fn upload_card(&self, cx: &mut Context<Self>) -> Div {
        let booted = self.booted(cx);
        let both = self.upload.railway.is_some() && self.upload.timetable.is_some();
        let button = |id: &'static str, kind: Kind, icon: Lucide, label: String| {
            Button::new(id)
                .outline()
                .small()
                .icon(icon)
                .label(label)
                .disabled(!booted)
                .on_click(cx.listener(move |this, _, _, cx| this.pick(kind, cx)))
        };
        let name = |picked: &Option<(PathBuf, String)>, otherwise: &str| {
            picked
                .as_ref()
                .map_or_else(|| otherwise.to_owned(), |(_, name)| name.clone())
        };
        let railway = button(
            "upload-railway",
            Kind::Railway,
            Lucide::Route,
            self.upload
                .railway
                .as_ref()
                .map_or_else(|| "Railway\u{2026}".to_owned(), |(_, name)| name.clone()),
        );
        let timetable = button(
            "upload-timetable",
            Kind::Timetable,
            Lucide::Clock,
            name(&self.upload.timetable, "Timetable\u{2026}"),
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_dashed()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Open your own"),
                    )
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(UPLOAD_DESCRIPTION),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(railway)
                    .child(timetable)
                    .child(div().flex_1())
                    .child(
                        Button::new("upload-operate")
                            .primary()
                            .small()
                            .icon(Lucide::Play)
                            .label("Operate")
                            .disabled(!booted || !both)
                            .on_click(cx.listener(|this, _, _, cx| this.operate_uploaded(cx))),
                    ),
            )
    }

    pub(super) fn home_screen(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let booted = self.booted(cx);
        let offer = self.saver(cx).and_then(|saver| saver.read(cx).offer(cx));
        let problem = self.app.read(cx).problem().cloned();
        let resume = offer.as_deref().map(|save| self.resume_card(save, cx));
        let scenarios: Vec<Div> = SCENARIOS
            .iter()
            .enumerate()
            .map(|(at, scenario)| self.scenario_card(at, scenario, cx))
            .collect();
        let upload = self.upload_card(cx);
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_base().font_weight(FontWeight::BOLD).child(TITLE))
                    .child(div().text_color(muted).child(DESCRIPTION)),
            )
            .child(
                Button::new("home-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .disabled(!booted)
                    .on_click(cx.listener(|this, _, _, cx| this.close_home(cx))),
            );
        let new_railway = self.new_card(
            (
                "Build a railway",
                "Start with an empty map and lay track, signals and stations.",
            ),
            ("home-new", "New railway", Lucide::FilePlus),
            AppModel::new_railway,
            cx,
        );
        let new_timetable = self.new_card(
            (
                "Build a timetable",
                "Write the services that run on a finished railway.",
            ),
            ("home-new-timetable", "New timetable", Lucide::Clock),
            AppModel::new_timetable,
            cx,
        );
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .children(resume)
            .child(new_railway)
            .child(new_timetable)
            .children(scenarios)
            .child(upload)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("home-saves")
                            .outline()
                            .small()
                            .icon(Lucide::Archive)
                            .label("Saves\u{2026}")
                            .disabled(!booted)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.app.update(cx, |app, cx| app.set_saves_open(true, cx));
                            })),
                    )
                    .child(
                        Button::new("home-tutorials")
                            .outline()
                            .small()
                            .icon(Lucide::GraduationCap)
                            .label("Tutorials")
                            .disabled(!booted)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tutorials_open = true;
                                cx.notify();
                            })),
                    ),
            )
            .children(
                offer
                    .is_some()
                    .then(|| div().text_color(muted).child(REPLACES)),
            );
        let card = card(672., cx)
            .id("welcome")
            .aria_label(TITLE)
            .child(header)
            .child(div().min_h_0().overflow_y_scrollbar().child(body))
            .children(problem.map(|problem| {
                line("welcome-problem", problem)
                    .text_color(cx.theme().danger)
                    .test_support()
            }))
            .children((!booted).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(muted)
                    .child(Spinner::new().small())
                    .child("Getting the editor ready\u{2026}")
            }))
            .test_support();
        backdrop("welcome-backdrop", card)
    }

    pub(super) fn tutorials_screen(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let booted = self.booted(cx);
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(
                        Button::new("tutorials-back")
                            .ghost()
                            .xsmall()
                            .icon(Lucide::ArrowLeft)
                            .tooltip("Back")
                            .accessibility_label("Back")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tutorials_open = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .id("tutorials-title")
                                    .aria_label(TUTORIALS_TITLE)
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .child(TUTORIALS_TITLE)
                                    .test_support(),
                            )
                            .child(div().text_color(muted).child(TUTORIALS_DESCRIPTION)),
                    ),
            )
            .child(
                Button::new("home-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .disabled(!booted)
                    .on_click(cx.listener(|this, _, _, cx| this.close_home(cx))),
            );
        let lessons: Vec<Div> = LessonId::ALL
            .into_iter()
            .enumerate()
            .map(|(index, lesson)| {
                let button_id = SharedString::from(format!("tutorial-start-{index}"));
                let label = format!("{}. {}", index + 1, lesson.title());
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label))
                            .child(div().text_color(muted).child(lesson.description())),
                    )
                    .child(
                        Button::new(button_id)
                            .primary()
                            .small()
                            .label("Start")
                            .disabled(!booted)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tutorials_open = false;
                                this.clear_problem(cx);
                                this.app
                                    .update(cx, |app, cx| app.start_tutorial(lesson, cx));
                            })),
                    )
            })
            .collect();
        let card = card(672., cx)
            .id("tutorials-screen")
            .aria_label(TUTORIALS_TITLE)
            .child(header)
            .child(
                div()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(div().flex().flex_col().gap_2().children(lessons)),
            )
            .test_support();
        backdrop("welcome-backdrop", card)
    }
}
