//! The trains that will need the signaller next.

use gpui_kit::{
    component::{ActiveTheme as _, scroll::ScrollableElement as _, tooltip::Tooltip},
    prelude::*,
    *,
};
use rail_session::{
    actions_due::{
        ActionRow, DELAYED_TITLE, NOTHING_DUE, ROW_TITLE, TITLE, action_cell, action_rows,
    },
    session::Session,
    shortcuts::ShortcutId,
};
use rail_sim::view_types::ActionPlace;

use super::{Ink, OperatePanel, act, centre, ghost, header, ink, keep_wheel, show_hide, title};
use crate::{commands::Command, fonts};

fn row(action: ActionRow, panel: &OperatePanel, cx: &App) -> impl IntoElement + use<> {
    let id = match action.place {
        ActionPlace::Train { train_id } => format!("due-train-{}", train_id.0),
        ActionPlace::Exit(cell) => format!("due-exit-{}-{}", cell.gx, cell.gy),
    };
    let (session, map) = (panel.session.clone(), panel.map.clone());
    let place = action.place;
    let delayed = action.delayed;
    div()
        .id(SharedString::from(id))
        .aria_label(format!("{} {}", action.headcode, action.due))
        .flex()
        .justify_between()
        .px_3()
        .py_0p5()
        .cursor_pointer()
        .hover(|this| this.bg(cx.theme().muted.opacity(0.5)))
        .tooltip(|window, cx| Tooltip::new(ROW_TITLE).build(window, cx))
        .on_click(move |_, _, cx| {
            let view = session.read(cx).view.clone();
            if let Some(cell) = view.and_then(|view| action_cell(place, &view)) {
                centre(&map, cell, cx);
            }
        })
        .child(
            div()
                .id("due-headcode")
                .font_family(fonts::HEADCODE_FAMILY)
                .when(delayed, |this| {
                    this.tooltip(|window, cx| Tooltip::new(DELAYED_TITLE).build(window, cx))
                })
                .child(action.headcode),
        )
        .child(
            div()
                .text_color(if action.urgent {
                    ink(Ink::Amber, cx)
                } else {
                    cx.theme().muted_foreground
                })
                .child(action.due),
        )
        .test_support()
}

fn list(panel: &OperatePanel, session: &Session, cx: &App) -> impl IntoElement + use<> {
    let rows = action_rows(session.view.as_deref());
    let handle = panel.actions_scroll.clone();
    let scrolls = handle.clone();
    let empty = rows.is_empty().then(|| {
        div()
            .id("nothing-due")
            .aria_label(NOTHING_DUE)
            .px_3()
            .text_color(cx.theme().muted_foreground)
            .child(NOTHING_DUE)
            .test_support()
    });
    keep_wheel(div(), move || scrolls.max_offset().y > px(0.))
        .relative()
        .flex_none()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .id("actions-list")
                .aria_label(TITLE)
                .max_h(px(144.))
                .overflow_y_scroll()
                .track_scroll(&handle)
                .py_1()
                .children(empty)
                .children(rows.into_iter().map(|action| row(action, panel, cx)))
                .test_support(),
        )
        .vertical_scrollbar(&handle)
}

pub(super) fn section(
    panel: &OperatePanel,
    session: &Session,
    cx: &App,
) -> impl IntoElement + use<> {
    let shown = session.show_actions_due;
    div()
        .flex_none()
        .child(
            header(cx).child(title(TITLE)).child(
                ghost("toggle-actions")
                    .label(show_hide(shown))
                    .accessibility_label(if shown {
                        "Hide actions due"
                    } else {
                        "Show actions due"
                    })
                    .aria_expanded(shown)
                    .tooltip(Command::Key(ShortcutId::OperateActionsDue).tooltip())
                    .on_click(act(&panel.session, Session::toggle_actions_due)),
            ),
        )
        .children(shown.then(|| list(panel, session, cx)))
}
