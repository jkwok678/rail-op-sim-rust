//! The boxes that say how close together is close.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};

use super::{AnalysisPanel, kept_ranges, rows::Check};

/// why: RailOS's box takes two digits.
const MAX_MINUTES: u32 = 99;

fn read_minutes(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits
        .then(|| text.parse().ok())
        .flatten()
        .filter(|&minutes| minutes <= MAX_MINUTES)
}

pub(super) struct MinutesBox {
    input: Entity<InputState>,
    _typed: Subscription,
}

impl MinutesBox {
    pub(super) fn new(check: Check, window: &mut Window, cx: &mut Context<AnalysisPanel>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let typed =
            cx.subscribe_in(
                &input,
                window,
                move |panel, input, event, window, cx| match event {
                    InputEvent::Change => {
                        if let Some(minutes) = read_minutes(&input.read(cx).value()) {
                            panel.set_minutes(check, minutes, window, cx);
                        }
                        cx.notify();
                    }
                    InputEvent::Blur => {
                        let ranges = kept_ranges(cx);
                        let minutes = match check {
                            Check::Arrivals => ranges.arrivals,
                            Check::Departures => ranges.departures,
                        };
                        set_text(input, minutes, window, cx);
                    }
                    InputEvent::Focus | InputEvent::PressEnter { .. } => {}
                },
            );
        Self {
            input,
            _typed: typed,
        }
    }

    pub(super) fn show(&self, minutes: u32, window: &mut Window, cx: &mut App) {
        set_text(&self.input, minutes, window, cx);
    }

    pub(super) fn render(&self, check: Check, cx: &App) -> AnyElement {
        let invalid = read_minutes(&self.input.read(cx).value()).is_none();
        let name = format!("{}: minutes apart", check.title());
        let flagged = if invalid {
            format!("{name}, invalid")
        } else {
            name.clone()
        };
        let inside = self.input.clone();
        let outside = self.input.clone();
        let danger = cx.theme().danger;
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .px_2()
            .py_0p5()
            .text_color(cx.theme().muted_foreground)
            .child("Within")
            .child(
                div()
                    .id(check.id("minutes"))
                    .aria_label(flagged)
                    .flex_none()
                    .w(px(56.))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        // why: or a focusable panel around the box takes the focus back.
                        window.prevent_default();
                        inside.update(cx, |input, cx| input.focus(window, cx));
                    })
                    // why: as in a browser, where a button or the map takes the focus from a box.
                    .on_mouse_down_out(move |_, window, cx| {
                        if outside.focus_handle(cx).is_focused(window) {
                            window.blur(cx);
                        }
                    })
                    .child(
                        Input::new(&self.input)
                            .small()
                            .aria_label(name)
                            .rounded_none()
                            .text_xs()
                            .when(invalid, |input| input.border_color(danger)),
                    )
                    .test_support(),
            )
            .child("min (0 is the same minute)")
            .into_any_element()
    }
}

fn set_text(input: &Entity<InputState>, minutes: u32, window: &mut Window, cx: &mut App) {
    input.update(cx, |input, cx| {
        input.set_value(minutes.to_string(), window, cx);
    });
}
