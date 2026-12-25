//! The list of keys.

use gpui_kit::{
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::*,
    *,
};
use rail_session::shortcuts::{
    DIALOG_DESCRIPTION, DIALOG_TITLE, Shortcut, ShortcutGroup, ShortcutId, shortcuts_in_group,
};

use super::Shell;
use crate::platform;

fn row(shortcut: Shortcut, cx: &App) -> Div {
    let keys = shortcut.keys(platform::IS_MAC).iter().map(|&key| {
        div()
            .min_w_5()
            .px_1()
            .flex()
            .justify_center()
            .rounded_sm()
            .bg(cx.theme().muted)
            .child(key)
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(shortcut.label),
        )
        // why: a leader ties each label to its keys across the gap.
        .child(div().flex_1().min_w_3().h_px().bg(cx.theme().border))
        .child(div().flex().flex_none().gap_0p5().children(keys))
}

fn section(group: ShortcutGroup, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(cx.theme().muted_foreground)
                .child(group.title().to_uppercase()),
        )
        .children(
            shortcuts_in_group(group)
                // why: the map draws no grid to show or hide.
                .filter(|shortcut| shortcut.id != ShortcutId::ToggleGrid)
                .map(|shortcut| row(shortcut, cx)),
        )
}

/// Over the whole window; a click outside it closes it.
pub(super) fn shortcuts_dialog(cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let close = cx.listener(|shell: &mut Shell, _: &ClickEvent, _, cx| shell.close_shortcuts(cx));
    let groups = |from: &[ShortcutGroup], cx: &App| {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap_3()
            .children(from.iter().map(|&group| section(group, cx)))
    };
    // why: the signalling keys alone are as long as all the rest.
    let (first, rest): (Vec<_>, Vec<_>) = ShortcutGroup::ALL
        .into_iter()
        .partition(|&group| group == ShortcutGroup::Operate);
    let card = div()
        .id("shortcuts-dialog")
        .aria_label(DIALOG_TITLE)
        .occlude()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(600.))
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
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .child(DIALOG_TITLE),
                        )
                        .child(
                            div()
                                .text_color(cx.theme().muted_foreground)
                                .child(DIALOG_DESCRIPTION),
                        ),
                )
                .child(
                    Button::new("shortcuts-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(|shell, _, _, cx| shell.close_shortcuts(cx))),
                ),
        )
        .child(
            div().min_h_0().overflow_y_scrollbar().child(
                div()
                    .flex()
                    .items_start()
                    .gap_6()
                    .child(groups(&first, cx))
                    .child(groups(&rest, cx)),
            ),
        )
        .test_support();
    div()
        .id("shortcuts-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(black().opacity(0.4))
        .on_click(close)
        .child(card)
}
