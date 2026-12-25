//! Shifting a service's times, reversing it and expanding its repeats.

use std::sync::Arc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::Button,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::RailMap,
    timetable::{
        Service, Severity, format_sim_time, has_errors, issues_for_service, repeat_group,
        reverse_service,
    },
};
use rail_editor::{
    Editor,
    timetable::{TimetableEditor, outcome_of, refusal_of, reverse_hint},
};

use crate::panels::builder::value_fields::number;

const EXPAND_HINT: &str =
    "Make each run of this service, and of the services linked to it, a service of its own";

/// Why the repeats cannot be expanded, or what expanding them will make.
type Expansion = Result<String, String>;

struct Shown {
    load: u64,
    service: Service,
    has_problems: bool,
    expansion: Expansion,
}

pub(super) struct ServiceTools {
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
    minutes: Entity<InputState>,
    expand_focus: FocusHandle,
    shown: Option<Shown>,
    /// Why the last shift moved nothing.
    problem: Option<SharedString>,
    asking: bool,
    _typed: Subscription,
}

impl ServiceTools {
    pub(super) fn new(
        timetable: Entity<TimetableEditor>,
        railway: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let minutes = cx.new(|cx| InputState::new(window, cx).default_value("1"));
        let typed = cx.subscribe(&minutes, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Blur) {
                this.timetable
                    .update(cx, |timetable, _| timetable.end_field_edit());
            }
            cx.notify();
        });
        Self {
            timetable,
            railway,
            minutes,
            expand_focus: cx.focus_handle().tab_stop(true),
            shown: None,
            problem: None,
            asking: false,
            _typed: typed,
        }
    }

    /// Follows the service shown, and the problems of the timetable.
    pub(super) fn sync(
        &mut self,
        shown: Option<(u64, &Service)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((load, service)) = shown else {
            if self.shown.take().is_some() {
                self.problem = None;
                self.asking = false;
                self.minutes
                    .update(cx, |input, cx| input.set_value("1", window, cx));
                cx.notify();
            }
            return;
        };
        let document = self.timetable.read(cx);
        let issues = document.issues();
        let has_problems = issues_for_service(issues, &service.reference)
            .iter()
            .any(|issue| issue.severity == Severity::Error);
        let group = repeat_group(document.timetable(), &service.reference);
        let expansion = match (refusal_of(group.as_ref(), has_errors(issues)), &group) {
            (None, Some(group)) => Ok(outcome_of(&service.reference, group)),
            (refusal, _) => Err(refusal.unwrap_or_default()),
        };
        // why: the question counts this service's runs, and a refused shift names a time, so neither outlasts an edit.
        if self
            .shown
            .as_ref()
            .is_none_or(|old| old.load != load || old.service != *service)
        {
            self.problem = None;
            self.asking = false;
        }
        self.shown = Some(Shown {
            load,
            service: service.clone(),
            has_problems,
            expansion,
        });
        cx.notify();
    }

    fn edit<R>(
        &self,
        cx: &mut Context<Self>,
        write: impl FnOnce(&mut TimetableEditor, &str, &RailMap) -> R,
    ) -> Option<R> {
        let reference = self.shown.as_ref()?.service.reference.clone();
        let map = Arc::clone(self.railway.read(cx).map());
        Some(self.timetable.update(cx, |timetable, cx| {
            cx.notify();
            write(timetable, &reference, &map)
        }))
    }

    /// The minutes typed, when they are a whole number of them above 0.
    fn minutes(&self, cx: &App) -> Option<f64> {
        number(&self.minutes.read(cx).value()).filter(|n| n.fract() == 0.0 && *n > 0.0)
    }

    fn shift(&mut self, direction: f64, cx: &mut Context<Self>) {
        let Some(minutes) = self.minutes(cx) else {
            return;
        };
        let refused = self.edit(cx, |timetable, reference, map| {
            timetable.shift_service(reference, direction * minutes * 60.0, Some(map))
        });
        self.problem = refused.flatten().map(|time| {
            format!(
                "Nothing moved: {} would fall outside 00:00 to 95:59.",
                format_sim_time(time, false)
            )
            .into()
        });
        cx.notify();
    }

    fn reverse(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let reversed = reverse_service(&shown.service);
        let map = Arc::clone(self.railway.read(cx).map());
        self.timetable.update(cx, |timetable, cx| {
            timetable.insert_service(&reversed, Some(&map));
            cx.notify();
        });
    }

    fn render_shift(&self, cx: &mut Context<Self>) -> Div {
        let valid = self.minutes(cx).is_some();
        let danger = cx.theme().danger;
        let inside = self.minutes.clone();
        let outside = self.minutes.clone();
        let name = if valid {
            "Minutes to shift by"
        } else {
            "Minutes to shift by, invalid"
        };
        let minutes = div()
            .id("shift-minutes")
            .aria_label(name)
            .w(px(64.))
            .flex_none()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // why: or a focusable panel around the box takes the focus back.
                window.prevent_default();
                inside.update(cx, |input, cx| input.focus(window, cx));
            })
            .on_mouse_down_out(move |_, window, cx| {
                if outside.focus_handle(cx).is_focused(window) {
                    window.blur(cx);
                }
            })
            .child(
                Input::new(&self.minutes)
                    .aria_label(name)
                    .small()
                    .rounded_none()
                    .text_xs()
                    .when(!valid, |input| input.border_color(danger)),
            )
            .test_support();
        let button = |id: &'static str, label: &'static str, hint: &'static str, direction| {
            Button::new(id)
                .outline()
                .xsmall()
                .flex_none()
                .label(label)
                .tooltip(hint)
                .disabled(!valid)
                .on_click(cx.listener(move |this, _, _, cx| this.shift(direction, cx)))
        };
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(caption("Shift times (min)", cx))
            .child(minutes)
            .child(button(
                "shift-earlier",
                "Earlier",
                "Move every time in this service earlier",
                -1.0,
            ))
            .child(button(
                "shift-later",
                "Later",
                "Move every time in this service later",
                1.0,
            ))
    }

    fn render_new_services(&self, shown: &Shown, cx: &mut Context<Self>) -> Div {
        let reverse = Button::new("reverse")
            .outline()
            .xsmall()
            .flex_none()
            .label("Reverse")
            .tooltip(reverse_hint(&shown.service, shown.has_problems))
            .disabled(shown.has_problems || shown.service.actions.len() < 2)
            .on_click(cx.listener(|this, _, _, cx| this.reverse(cx)));
        let refused = shown.expansion.is_err();
        let hint = match &shown.expansion {
            Ok(_) => EXPAND_HINT.to_owned(),
            Err(refusal) => refusal.clone(),
        };
        // why: a disabled button could not take the focus it is given once the repeats are gone.
        let expand = Button::new("expand")
            .outline()
            .xsmall()
            .flex_none()
            .label("Expand repeats")
            .tooltip(hint)
            .track_focus(&self.expand_focus)
            .aria_expanded(self.asking)
            .when(refused, |button| button.opacity(0.5))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.shown.as_ref().is_some_and(|s| s.expansion.is_ok()) {
                    this.asking = !this.asking;
                    cx.notify();
                }
            }));
        div()
            .mt_1()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .child(caption("New services from this one", cx))
            .child(reverse)
            .child(expand)
    }

    fn render_question(&self, outcome: &str, cx: &mut Context<Self>) -> Div {
        let outcome = SharedString::from(outcome.to_owned());
        let cancel = Button::new("expand-cancel")
            .outline()
            .xsmall()
            .flex_none()
            .label("Cancel")
            .on_click(cx.listener(|this, _, window, cx| {
                this.asking = false;
                this.expand_focus.focus(window, cx);
                cx.notify();
            }));
        let confirm = Button::new("expand-confirm")
            .outline()
            .xsmall()
            .flex_none()
            .label("Expand")
            .tooltip("Undo brings the repeats back")
            .on_click(cx.listener(|this, _, window, cx| {
                this.asking = false;
                this.edit(cx, |timetable, reference, map| {
                    timetable.expand_repeats(reference, Some(map));
                });
                this.expand_focus.focus(window, cx);
            }));
        div()
            .mt_1()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .id("expand-question")
                    .aria_label(outcome.clone())
                    .flex_1()
                    .min_w_0()
                    .text_size(px(10.))
                    .text_color(cx.theme().muted_foreground)
                    .child(outcome)
                    .test_support(),
            )
            .child(cancel)
            .child(confirm)
    }
}

fn caption(text: &'static str, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .text_size(px(10.))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl Render for ServiceTools {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(shown) = &self.shown else {
            return div();
        };
        let problem = self.problem.clone().map(|problem| {
            div()
                .id("shift-problem")
                .aria_label(problem.clone())
                .mt_1()
                .text_size(px(10.))
                .text_color(cx.theme().danger)
                .child(problem)
                .test_support()
        });
        let question = match &shown.expansion {
            Ok(outcome) if self.asking => Some(self.render_question(outcome, cx)),
            _ => None,
        };
        div()
            .mt_2()
            .border_1()
            .border_color(cx.theme().border)
            .px_2()
            .py_1()
            .child(self.render_shift(cx))
            .children(problem)
            .child(self.render_new_services(shown, cx))
            .children(question)
    }
}
