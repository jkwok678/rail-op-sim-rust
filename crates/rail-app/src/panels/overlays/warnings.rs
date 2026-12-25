//! The warning lines, in the column at the top centre of the map.

use gpui_kit::{
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_session::session::Session;

use crate::{map_view::MapView, shell::AppModel};

const REMOVE: &str = "Remove this warning";

pub struct Column {
    session: Entity<Session>,
}

impl Column {
    pub fn new(
        session: Entity<Session>,
        _map: Entity<MapView>,
        _app: Entity<AppModel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&session, |_, session, cx| {
            let held = {
                let session = session.read(cx);
                session.clock_held_by_warnings && session.warnings.is_empty()
            };
            // why: lines that go from under the pointer send no word that it has left them.
            if held {
                session.update(cx, |session, cx| {
                    session.hold_clock_for_warnings(false);
                    cx.notify();
                });
            }
            cx.notify();
        })
        .detach();
        Self { session }
    }

    fn hover(&mut self, inside: bool, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            if !inside {
                session.hold_clock_for_warnings(false);
            } else if !session.warnings.is_empty() {
                session.hold_clock_for_warnings(true);
            }
            cx.notify();
        });
    }

    fn remove(&mut self, seq: u64, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            session.hold_clock_for_warnings(false);
            session.remove_warning(seq);
            cx.notify();
        });
    }
}

impl Render for Column {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let warnings = &self.session.read(cx).warnings;
        if warnings.is_empty() {
            return div().into_any_element();
        }
        let theme = cx.theme();
        let (newest, older) = if theme.is_dark() {
            (rgb(0xff6467), rgb(0x8ec5ff))
        } else {
            (rgb(0xc10007), rgb(0x1447e6))
        };
        let lines = warnings.iter().rev().enumerate().map(|(at, warning)| {
            let seq = warning.seq;
            let text = SharedString::from(warning.text.clone());
            div()
                .id(("warning-line", seq))
                .aria_label(text.clone())
                .flex()
                .items_start()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .bg(theme.background.opacity(0.9))
                .py_0p5()
                .pl_2()
                .pr_0p5()
                .shadow_sm()
                .text_xs()
                .map(|line| {
                    if at == 0 {
                        line.font_weight(FontWeight::BOLD).text_color(newest)
                    } else {
                        line.text_color(older)
                    }
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| this.remove(seq, cx)),
                )
                .child(div().flex_1().min_w_0().child(text.clone()))
                .child(
                    Button::new(("warning-remove", seq))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .text_color(theme.muted_foreground)
                        .tooltip(REMOVE)
                        .accessibility_label(format!("Remove warning: {text}"))
                        .on_click(cx.listener(move |this, _, _, cx| this.remove(seq, cx))),
                )
                .test_support()
        });
        div()
            .id("warnings")
            .role(Role::Log)
            .aria_label("Warnings")
            .occlude()
            .w_full()
            .flex()
            .flex_col()
            .gap_0p5()
            .on_hover(cx.listener(|this, inside: &bool, _, cx| this.hover(*inside, cx)))
            .children(lines)
            .test_support()
            .into_any_element()
    }
}
