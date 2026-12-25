//! Random delays and failures, closed until asked for, as most sessions run without.

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::ButtonVariants as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};
use rail_session::{
    disruption_settings::{
        DELAYS_LABEL, FAILURE_HOURS_LABEL, FAILURE_HOURS_PLACEHOLDER, FAILURES_LABEL, FailureRate,
        TITLE, failure_rate, level_label, parse_failure_hours,
    },
    operate_panel::controls_live,
    session::Session,
};
use rail_sim::disruptions::DisruptionLevel;

use super::{OperatePanel, button, ghost, header, show_hide, title};

const LEVELS: [DisruptionLevel; 4] = [
    DisruptionLevel::None,
    DisruptionLevel::Minor,
    DisruptionLevel::Moderate,
    DisruptionLevel::Major,
];

/// why: keeps its own text, so typing does not wait for the engine to answer.
pub(super) struct HoursBox {
    input: Entity<InputState>,
    _typed: Subscription,
}

impl OperatePanel {
    /// The box lasts only while the rate can still be set.
    pub(super) fn follow_hours(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let FailureRate::Input(saved) = failure_rate(self.session.read(cx).view.as_deref()) else {
            self.hours = None;
            return;
        };
        if self.hours.is_some() {
            return;
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(FAILURE_HOURS_PLACEHOLDER)
                .default_value(saved)
        });
        let typed = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let typed = input.read(cx).value();
                let (digits, hours) = parse_failure_hours(&typed);
                if digits != typed.as_ref() {
                    input.update(cx, |input, cx| input.set_value(digits, window, cx));
                }
                this.session.update(cx, |session, cx| {
                    session.set_train_failure_hours(hours);
                    cx.notify();
                });
            },
        );
        self.hours = Some(HoursBox {
            input,
            _typed: typed,
        });
    }
}

#[derive(Clone, Copy)]
enum Setting {
    Delays,
    Failures,
}

fn levels(
    setting: Setting,
    entity: &Entity<Session>,
    session: &Session,
    cx: &App,
) -> impl IntoElement + use<> {
    let (prefix, label) = match setting {
        Setting::Delays => ("delays", DELAYS_LABEL),
        Setting::Failures => ("failures", FAILURES_LABEL),
    };
    let live = controls_live(session.view.as_deref(), session.status);
    let current = session.view.as_ref().map(|view| match setting {
        Setting::Delays => view.disruptions.delays,
        Setting::Failures => view.disruptions.failures,
    });
    let buttons = LEVELS.map(|level| {
        let active = current == Some(level);
        let name = level_label(level);
        let id = SharedString::from(format!("{prefix}-{name}"));
        let choice = if active {
            button(id).secondary()
        } else {
            ghost(id)
        };
        let entity = entity.clone();
        choice
            .label(name)
            .toggled(active)
            .disabled(!live)
            .on_click(move |_, _, cx| {
                entity.update(cx, |session, cx| {
                    match setting {
                        Setting::Delays => session.set_delay_mode(level),
                        Setting::Failures => session.set_failure_mode(level),
                    }
                    cx.notify();
                });
            })
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .child(
            div()
                .w_full()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .children(buttons)
}

fn hours(panel: &OperatePanel, session: &Session, cx: &App) -> Option<AnyElement> {
    let label = div()
        .text_color(cx.theme().muted_foreground)
        .child(FAILURE_HOURS_LABEL);
    let row = div().flex().items_center().justify_between().gap_2();
    match failure_rate(session.view.as_deref()) {
        FailureRate::Hidden => None,
        FailureRate::Input(_) => panel.hours.as_ref().map(|hours| {
            row.child(label)
                .child(
                    div()
                        .id("failure-rate")
                        .aria_label(FAILURE_HOURS_LABEL)
                        .flex_none()
                        .w_16()
                        .child(
                            Input::new(&hours.input)
                                .xsmall()
                                .aria_label(FAILURE_HOURS_LABEL)
                                .rounded_none()
                                .text_right(),
                        )
                        .test_support(),
                )
                .into_any_element()
        }),
        FailureRate::Shown(hours) => Some(
            row.id("failure-hours")
                .aria_label(hours.clone())
                .child(label)
                .child(hours)
                .test_support()
                .into_any_element(),
        ),
    }
}

pub(super) fn section(
    entity: &Rc<Entity<OperatePanel>>,
    panel: &OperatePanel,
    session: &Session,
    cx: &App,
) -> impl IntoElement + use<> {
    let shown = panel.disruptions_shown;
    let entity = Rc::clone(entity);
    let body = shown.then(|| {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .px_3()
            .py_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(levels(Setting::Delays, &panel.session, session, cx))
            .children(hours(panel, session, cx))
            .child(levels(Setting::Failures, &panel.session, session, cx))
    });
    div()
        .flex_none()
        .child(
            header(cx).child(title(TITLE)).child(
                ghost("toggle-disruptions")
                    .label(show_hide(shown))
                    .accessibility_label(if shown {
                        "Hide disruptions"
                    } else {
                        "Show disruptions"
                    })
                    .aria_expanded(shown)
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |panel, cx| {
                            panel.disruptions_shown = !panel.disruptions_shown;
                            cx.notify();
                        });
                    }),
            ),
        )
        .children(body)
}
