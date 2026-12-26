//! The welcome screen and the saves dialog, which need no session.

mod home;
mod saves;

use gpui_kit::{
    component::{
        ActiveTheme as _,
        input::{InputEvent, InputState},
        select::SelectState,
    },
    prelude::*,
    *,
};
use rail_session::documents::{OperateBlocked, SCENARIOS};

use self::{home::Upload, saves::Saves};
use crate::{
    saving::Saver,
    shell::{AppEvent, AppModel},
};

/// Which of the welcome screens is up.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Home,
    /// Holds what [`AppModel::railway_at_hand`] said when the step was opened.
    Timetable(Result<usize, OperateBlocked>),
    Operate,
    Tutorials,
}

pub struct Welcome {
    app: Entity<AppModel>,
    /// The timetable picked for each of [`SCENARIOS`].
    timetables: Vec<Entity<SelectState<Vec<SharedString>>>>,
    upload: Upload,
    saves: Saves,
    step: Step,
    name: Entity<InputState>,
    new_name: Entity<InputState>,
    watched: Option<(EntityId, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl Welcome {
    /// Made once, and drawn over the whole window. What it shows follows
    /// [`AppModel::home_open`] and [`AppModel::saves_open`].
    pub fn new(app: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let timetables = SCENARIOS
            .iter()
            .map(|scenario| {
                let labels: Vec<SharedString> = scenario
                    .timetables
                    .iter()
                    .map(|t| format!("{} \u{b7} {} services", t.label, t.services).into())
                    .collect();
                let chosen = scenario
                    .timetables
                    .iter()
                    .position(|t| t.id == scenario.default_timetable)
                    .unwrap_or(0);
                let chosen = gpui_kit::component::IndexPath::default().row(chosen);
                cx.new(|cx| SelectState::new(labels, Some(chosen), window, cx))
            })
            .collect();
        let name = cx.new(|cx| InputState::new(window, cx));
        let new_name = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.observe_in(&app, window, Self::on_app),
            cx.subscribe_in(&app, window, |this, _, event, _, cx| {
                if let AppEvent::SnapshotReady(id) = event {
                    this.snapshot_ready(*id, cx);
                }
            }),
            cx.subscribe_in(&name, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.save_typed(window, cx),
                InputEvent::Change => this.name_edited(cx),
                InputEvent::Focus | InputEvent::Blur => {}
            }),
            cx.subscribe_in(&new_name, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.rename_typed(window, cx);
                }
            }),
        ];
        Self {
            app,
            timetables,
            upload: Upload::default(),
            saves: Saves::default(),
            step: Step::Home,
            name,
            new_name,
            watched: None,
            _subscriptions: subscriptions,
        }
    }

    fn on_app(&mut self, app: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) {
        let saver = app.read(cx).saver();
        if self.watched.as_ref().map(|(id, _)| *id) != saver.as_ref().map(Entity::entity_id) {
            self.watched = saver.map(|saver| {
                let subscription = cx.observe(&saver, |_, _, cx| cx.notify());
                (saver.entity_id(), subscription)
            });
        }
        if !app.read(cx).home_open() {
            self.step = Step::Home;
        }
        self.saves_follow(window, cx);
        cx.notify();
    }

    fn saver(&self, cx: &App) -> Option<Entity<Saver>> {
        self.app.read(cx).saver()
    }

    /// Whether the stored autosave has been read, or there is none to read.
    fn booted(&self, cx: &App) -> bool {
        self.saver(cx).is_none_or(|saver| saver.read(cx).booted())
    }

    /// Backs out of one step, as Escape does.
    pub fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.app.read(cx).saves_open() {
            self.escape_saves(window, cx);
        } else if self.step != Step::Home {
            self.go(Step::Home, cx);
        } else {
            self.close_home(cx);
        }
    }

    fn go(&mut self, step: Step, cx: &mut Context<Self>) {
        self.clear_problem(cx);
        self.step = step;
        cx.notify();
    }

    fn close_home(&mut self, cx: &mut Context<Self>) {
        // why: before the autosave has been read, closing would lose the resume.
        if self.booted(cx) {
            self.app.update(cx, |app, cx| app.close_home(cx));
        }
    }
}

/// The dimmed window behind a dialog, and the dialog in the middle of it.
fn backdrop(id: &'static str, card: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(black().opacity(0.4))
        .child(card)
}

fn card(width: f32, cx: &App) -> Div {
    div()
        .occlude()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(width))
        .max_w_full()
        .max_h_full()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .text_xs()
        .shadow_lg()
}

/// A line of text that can be found and read by its id.
fn line(id: impl Into<SharedString>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div().id(id.into()).aria_label(text.clone()).child(text)
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        if app.saves_open() {
            self.saves_dialog(cx).into_any_element()
        } else if app.home_open() {
            match self.step {
                Step::Home => self.home_screen(cx),
                Step::Timetable(railway) => self.timetable_screen(railway, cx),
                Step::Operate => self.operate_screen(cx),
                Step::Tutorials => self.tutorials_screen(cx),
            }
        } else {
            Empty.into_any_element()
        }
    }
}
