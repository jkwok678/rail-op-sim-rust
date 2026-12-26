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
    documents::{OperateBlocked, SCENARIOS, Scenario, open_railway, open_timetable},
    plural::plural,
    saves::{OpenedSave, saved_at},
    tutorials::LessonId,
};

use super::{Step, Welcome, backdrop, card, line};
use crate::{
    railos_import::{
        convert_railos_files, is_railos_image_path, is_railos_path, read_railos_source_files,
    },
    railway::Source,
    shell::AppModel,
};

const TITLE: &str = "Rail Ops Sim";
const DESCRIPTION: &str = "Build a railway, write its timetable, then run it as the signaller.";
const TIMETABLE_TITLE: &str = "Build a timetable";
const TIMETABLE_DESCRIPTION: &str =
    "A timetable runs on a complete railway: every element named and directed. It starts empty.";
const OPERATE_TITLE: &str = "Operate a railway";
const OPERATE_DESCRIPTION: &str =
    "Pick a ready-made railway, or open your own railway and timetable.";
const TUTORIALS_TITLE: &str = "Tutorials";
const TUTORIALS_DESCRIPTION: &str =
    "A few minutes each, best done in order. Every step waits until you have done it.";
const UPLOAD_DESCRIPTION: &str = "A saved railway and timetable (.json or .yaml), or a RailOS .rly and .ttb. Pick any images a .rly uses along with it.";
const REPLACES: &str =
    "Building or loading something new replaces the work you can resume. You will be asked first.";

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

/// Asks for files. `None` when the player picks nothing.
fn ask_for_files(
    multiple: bool,
    cx: &App,
) -> impl Future<Output = Option<Result<Vec<PathBuf>, String>>> + use<> {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple,
        prompt: None,
    });
    async move {
        match paths.await {
            Ok(Ok(Some(paths))) if !paths.is_empty() => Some(Ok(paths)),
            Ok(Err(error)) => Some(Err(error.to_string())),
            Ok(Ok(Some(_))) | Ok(Ok(None)) | Err(_) => None,
        }
    }
}

const fn lesson_icon(lesson: LessonId) -> Lucide {
    match lesson {
        LessonId::Operate => Lucide::TrainFront,
        LessonId::Build => Lucide::Route,
        LessonId::Timetable => Lucide::Clock,
        LessonId::Pass => Lucide::ArrowLeftRight,
        LessonId::Control => Lucide::Hand,
    }
}

/// What a [`Welcome::choice_card`] shows.
struct Choice {
    id: SharedString,
    icon: Lucide,
    title: SharedString,
    description: SharedString,
    enabled: bool,
}

impl Welcome {
    pub(super) fn clear_problem(&mut self, cx: &mut Context<Self>) {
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
        // why: a RailOS .rly railway can be picked together with its background pictures.
        let picked = ask_for_files(matches!(kind, Kind::Railway), cx);
        self.upload.reading = Some(cx.spawn(async move |this, cx| {
            let Some(picked) = picked.await else { return };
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

    /// Starts a timetable on a railway of the player's own.
    fn pick_timetable_railway(&mut self, cx: &mut Context<Self>) {
        self.clear_problem(cx);
        let picked = ask_for_files(true, cx);
        self.upload.reading = Some(cx.spawn(async move |this, cx| {
            let Some(picked) = picked.await else { return };
            // why: this fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                this.app.update(cx, |app, cx| match picked {
                    Ok(paths) => app.new_timetable_on(paths, cx),
                    Err(error) => app.set_problem(Some(error.into()), cx),
                });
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
                    .child(
                        Icon::new(Lucide::RotateCcw)
                            .size_5()
                            .flex_none()
                            .text_color(cx.theme().primary),
                    )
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

    /// A whole card that is one button.
    fn choice_card(
        &self,
        choice: Choice,
        choose: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Choice {
            id,
            icon,
            title,
            description,
            enabled,
        } = choice;
        let enabled = enabled && self.booted(cx);
        let theme = cx.theme();
        let (wash, ring) = (theme.muted, theme.ring);
        div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(title.clone())
            .flex()
            .flex_col()
            .items_start()
            .gap_1p5()
            .min_w_0()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                Icon::new(icon)
                    .size_5()
                    .flex_none()
                    .text_color(theme.primary),
            )
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
            .child(
                line(format!("{id}-description"), description)
                    .w_full()
                    .line_height(relative(1.6))
                    .text_color(theme.muted_foreground)
                    .test_support(),
            )
            .map(|card| {
                if enabled {
                    card.tab_index(0)
                        .cursor_pointer()
                        .hover(move |style| style.bg(wash))
                        .focus_visible(move |style| style.border_color(ring))
                        // why: as the kit's buttons, a press must not take the focus.
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(cx.listener(move |this, _, _, cx| choose(this, cx)))
                } else {
                    card.opacity(0.5)
                }
            })
            .test_support()
            .into_any_element()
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

    /// The box every step is shown in: its heading, its body, and what went wrong.
    fn screen(
        &self,
        id: &'static str,
        (title, description): (&'static str, &'static str),
        body: Div,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let booted = self.booted(cx);
        let problem = self.app.read(cx).problem().cloned();
        let back = (self.step != Step::Home).then(|| {
            Button::new("welcome-back")
                .ghost()
                .xsmall()
                .icon(Lucide::ArrowLeft)
                .tooltip("Back")
                .accessibility_label("Back")
                .on_click(cx.listener(|this, _, _, cx| this.go(Step::Home, cx)))
        });
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div().flex().items_center().gap_1().children(back).child(
                            line(format!("{id}-title"), title)
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .test_support(),
                        ),
                    )
                    .child(
                        div()
                            .line_height(relative(1.6))
                            .text_color(muted)
                            .child(description),
                    ),
            )
            .child(
                Button::new("home-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .accessibility_label("Close")
                    .disabled(!booted)
                    .on_click(cx.listener(|this, _, _, cx| this.close_home(cx))),
            );
        let card = card(672., cx)
            .id(id)
            .aria_label(title)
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
        backdrop("welcome-backdrop", card).into_any_element()
    }

    pub(super) fn home_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let booted = self.booted(cx);
        let offer = self.saver(cx).and_then(|saver| saver.read(cx).offer(cx));
        let resume = offer.as_deref().map(|save| self.resume_card(save, cx));
        let railway = self.choice_card(
            Choice {
                id: "home-new".into(),
                icon: Lucide::Route,
                title: "Build a railway".into(),
                description: "Start with an empty map and lay track, signals and stations.".into(),
                enabled: true,
            },
            |this, cx| {
                this.clear_problem(cx);
                this.app.update(cx, AppModel::new_railway);
            },
            cx,
        );
        let timetable = self.choice_card(
            Choice {
                id: "home-new-timetable".into(),
                icon: Lucide::Clock,
                title: TIMETABLE_TITLE.into(),
                description: "Write the services that run on a finished railway.".into(),
                enabled: true,
            },
            |this, cx| {
                let railway = this.app.read(cx).railway_at_hand(cx);
                this.go(Step::Timetable(railway), cx);
            },
            cx,
        );
        let operate = self.choice_card(
            Choice {
                id: "home-operate".into(),
                icon: Lucide::TrainFront,
                title: OPERATE_TITLE.into(),
                description:
                    "Set routes and run trains to time on a ready-made railway or your own.".into(),
                enabled: true,
            },
            |this, cx| this.go(Step::Operate, cx),
            cx,
        );
        let tutorials = Button::new("home-tutorials")
            .outline()
            .small()
            .icon(Lucide::GraduationCap)
            .label(TUTORIALS_TITLE)
            .disabled(!booted)
            .on_click(cx.listener(|this, _, _, cx| this.go(Step::Tutorials, cx)));
        let saves = Button::new("home-saves")
            .outline()
            .small()
            .icon(Lucide::Archive)
            .label("Saves\u{2026}")
            .disabled(!booted)
            .on_click(cx.listener(|this, _, _, cx| {
                this.app.update(cx, |app, cx| app.set_saves_open(true, cx));
            }));
        let replaces = offer.is_some().then(|| {
            div()
                .text_color(cx.theme().muted_foreground)
                .child(REPLACES)
        });
        let body = div()
            .flex()
            .flex_col()
            .gap_4()
            .children(resume)
            .child(
                div()
                    .grid()
                    .grid_cols(3)
                    .gap_2()
                    .child(railway)
                    .child(timetable)
                    .child(operate),
            )
            .child(div().flex().gap_2().child(tutorials).child(saves))
            .children(replaces);
        self.screen("welcome", (TITLE, DESCRIPTION), body, cx)
    }

    pub(super) fn timetable_screen(
        &self,
        railway: Result<usize, OperateBlocked>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self.choice_card(
            Choice {
                id: "timetable-current".into(),
                icon: Lucide::Route,
                title: "Use the current railway".into(),
                description: match railway {
                    Ok(total) => {
                        format!("{}, ready for services.", plural(total, "track element")).into()
                    }
                    Err(blocked) => blocked.to_string().into(),
                },
                enabled: railway.is_ok(),
            },
            |this, cx| {
                this.clear_problem(cx);
                this.app.update(cx, AppModel::new_timetable);
            },
            cx,
        );
        let open = self.choice_card(
            Choice {
                id: "timetable-open".into(),
                icon: Lucide::FolderOpen,
                title: "Open a railway file".into(),
                description: "A saved railway (.json or .yaml) or a RailOS railway (.rly).".into(),
                enabled: true,
            },
            Self::pick_timetable_railway,
            cx,
        );
        let body = div().grid().grid_cols(2).gap_2().child(current).child(open);
        self.screen(
            "timetable-screen",
            (TIMETABLE_TITLE, TIMETABLE_DESCRIPTION),
            body,
            cx,
        )
    }

    pub(super) fn operate_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let scenarios: Vec<Div> = SCENARIOS
            .iter()
            .enumerate()
            .map(|(at, scenario)| self.scenario_card(at, scenario, cx))
            .collect();
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .children(scenarios)
            .child(self.upload_card(cx));
        self.screen(
            "operate-screen",
            (OPERATE_TITLE, OPERATE_DESCRIPTION),
            body,
            cx,
        )
    }

    pub(super) fn tutorials_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut lessons = Vec::new();
        for (index, lesson) in LessonId::ALL.into_iter().enumerate() {
            lessons.push(self.choice_card(
                Choice {
                    id: format!("tutorial-start-{index}").into(),
                    icon: lesson_icon(lesson),
                    title: format!("{}. {}", index + 1, lesson.title()).into(),
                    description: lesson.description().into(),
                    enabled: true,
                },
                move |this, cx| {
                    this.clear_problem(cx);
                    this.app
                        .update(cx, |app, cx| app.start_tutorial(lesson, cx));
                },
                cx,
            ));
        }
        let body = div().grid().grid_cols(2).gap_2().children(lessons);
        self.screen(
            "tutorials-screen",
            (TUTORIALS_TITLE, TUTORIALS_DESCRIPTION),
            body,
            cx,
        )
    }
}
