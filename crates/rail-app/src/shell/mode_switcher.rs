//! The choice of mode, at the top of the map.

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_session::{documents::OperateBlocked, saves::AppMode, shortcuts::ShortcutId};

use super::Shell;
use crate::commands::Command;

/// `blocked` is why operate cannot be taken up.
pub(super) fn mode_switcher(
    mode: AppMode,
    blocked: Option<OperateBlocked>,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let choice = |id: &'static str, to: AppMode, icon: Lucide, cx: &mut Context<Shell>| {
        let key = match to {
            AppMode::Operate => ShortcutId::ModeOperate,
            AppMode::Railway | AppMode::Timetable => ShortcutId::ModeRailway,
        };
        let reason = (to == AppMode::Operate)
            .then_some(blocked)
            .flatten()
            .map(|blocked| blocked.to_string());
        let locked = reason.is_some();
        // why: the mode keys are off while operating, so a slip cannot end the session.
        let tooltip = reason.unwrap_or_else(|| {
            if mode == AppMode::Operate {
                key.shortcut().label.to_owned()
            } else {
                Command::Key(key).tooltip()
            }
        });
        let active = mode == to;
        Button::new(id)
            .small()
            .map(|button| {
                if active {
                    button.secondary()
                } else {
                    button.ghost()
                }
            })
            .selected(active)
            .icon(icon)
            .label(to.label())
            .tooltip(tooltip)
            // why: a locked mode is still clicked, which is how the reason is said.
            .when(locked, |button| button.opacity(0.5))
            .on_click(cx.listener(move |shell, _, window, cx| {
                shell.request_mode(to, window, cx);
            }))
    };
    let railway = choice("mode-railway", AppMode::Railway, Lucide::Route, cx);
    let operate = choice("mode-operate", AppMode::Operate, Lucide::TrainFront, cx);
    div()
        .absolute()
        .top_4()
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .id("mode-switcher")
                .aria_label("Mode")
                .occlude()
                .flex()
                .gap_1()
                .p_1()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background.opacity(0.95))
                .shadow_sm()
                .child(railway)
                .child(operate)
                .test_support(),
        )
}
