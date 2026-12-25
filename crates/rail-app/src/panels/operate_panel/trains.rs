//! The trains on the railway, or why there are none to list.

use gpui_kit::{
    component::{
        ActiveTheme as _, button::ButtonVariants as _, scroll::ScrollableElement as _,
        spinner::Spinner, tooltip::Tooltip,
    },
    prelude::*,
    *,
};
use rail_session::{
    actions_due::train_cell,
    operate_panel::{
        ERROR_TITLE, NOTE_BADGE, RESTART, SIGNALLER_BADGE, SIGNALLER_BADGE_TITLE, STARTING,
        TRAIN_COLUMNS, TrainList, train_list, train_row,
    },
    session::Session,
};
use rail_sim::view_types::TrainView;

use super::{Ink, OperatePanel, TRAIN_LIST_MIN, act, button, centre, ink, keep_wheel};
use crate::fonts;

const TRAIN_WIDTH: Pixels = px(112.);
const STATUS_WIDTH: Pixels = px(100.);
const ROW_HEIGHT: Pixels = px(20.);

fn container() -> Div {
    div().flex_1().min_h(TRAIN_LIST_MIN).flex().flex_col()
}

fn columns() -> Div {
    div().w_full().flex().items_center()
}

fn train_column() -> Div {
    div()
        .flex_none()
        .w(TRAIN_WIDTH)
        .pl_3()
        .flex()
        .items_center()
        .gap_1()
}

fn status_column() -> Div {
    div().flex_none().w(STATUS_WIDTH).pr_1().truncate()
}

fn next_column() -> Div {
    div().flex_1().min_w_0().pr_3().truncate()
}

fn badge(id: &'static str, text: &'static str, title: String, fill: u32, colour: Hsla) -> Div {
    div().flex_none().child(
        div()
            .id(id)
            .px_1()
            .rounded(px(4.))
            .bg(Hsla::from(rgb(fill)).opacity(0.15))
            .font_family(fonts::UI_FAMILY)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(9.))
            .line_height(px(14.))
            .text_color(colour)
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            .child(text),
    )
}

fn row(
    train: &TrainView,
    session: &Entity<Session>,
    panel: &Entity<OperatePanel>,
    cx: &App,
) -> AnyElement {
    let row = train_row(train);
    let id = row.id;
    let cell = train_cell(train);
    let session = session.clone();
    let panel = panel.clone();
    let mut said = format!("{} {} {}", row.headcode, row.status, row.next);
    if row.signaller_control {
        said.push_str(" (signaller control)");
    }
    if let Some(note) = &row.note {
        said.push_str(&format!(" ({note})"));
    }
    columns()
        .id(SharedString::from(format!("train-{}", id.0)))
        .aria_label(said)
        .h(ROW_HEIGHT)
        .cursor_pointer()
        .hover(|this| this.bg(cx.theme().muted.opacity(0.5)))
        .when_some(row.title, |this, title| {
            this.tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
        })
        .on_click(move |_, _, cx| {
            if let Some(cell) = cell {
                let map = panel.read(cx).map.clone();
                centre(&map, cell, cx);
            }
        })
        .on_mouse_down(MouseButton::Right, move |event, _, cx| {
            cx.stop_propagation();
            let at = event.position;
            session.update(cx, |session, cx| {
                session.open_train_menu(id, f32::from(at.x), f32::from(at.y));
                cx.notify();
            });
        })
        .child(
            train_column()
                .font_family(fonts::HEADCODE_FAMILY)
                .child(div().flex_none().child(row.headcode))
                .when(row.signaller_control, |this| {
                    this.child(badge(
                        "signaller-badge",
                        SIGNALLER_BADGE,
                        SIGNALLER_BADGE_TITLE.to_owned(),
                        0x00fe_9a00,
                        ink(Ink::Amber, cx),
                    ))
                })
                .when_some(row.note, |this, note| {
                    this.child(badge(
                        "note-badge",
                        NOTE_BADGE,
                        note,
                        0x0000_a6f4,
                        ink(Ink::Sky, cx),
                    ))
                }),
        )
        .child(
            status_column()
                .when(row.attention, |this| this.text_color(ink(Ink::Amber, cx)))
                .child(row.status),
        )
        .child(
            next_column()
                .text_color(cx.theme().muted_foreground)
                .child(row.next),
        )
        .test_support()
        .into_any_element()
}

fn stopped(entity: &Entity<Session>, error: String, cx: &App) -> impl IntoElement + use<> {
    div()
        .id("panel-error")
        .aria_label(error.clone())
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().danger.opacity(0.1))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().danger)
                .child(ERROR_TITLE),
        )
        .child(div().text_color(cx.theme().muted_foreground).child(error))
        .child(
            div().flex().child(
                button("restart-session")
                    .primary()
                    .label(RESTART)
                    .on_click(act(entity, Session::restart)),
            ),
        )
        .test_support()
}

fn message(id: &'static str, text: &'static str, cx: &App) -> impl IntoElement + use<> {
    div()
        .id(id)
        .aria_label(text)
        .p_3()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .test_support()
}

pub(super) fn list(panel: &OperatePanel, session: &Session, cx: &App) -> AnyElement {
    let entity = &panel.session;
    let view = session.view.as_deref();
    match train_list(view, session.status, session.error.as_deref()) {
        TrainList::Error(error) => container()
            .child(
                div()
                    .id("trains-error")
                    .size_full()
                    .overflow_y_scroll()
                    .child(stopped(entity, error, cx)),
            )
            .into_any_element(),
        TrainList::Starting => container()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(cx.theme().muted_foreground)
                    .child(Spinner::new())
                    .child(message("trains-starting", STARTING, cx)),
            )
            .into_any_element(),
        TrainList::Empty(text) => container()
            .child(message("trains-empty", text, cx))
            .into_any_element(),
        TrainList::Rows(count) => rows(panel, count, cx),
    }
}

fn rows(panel: &OperatePanel, count: usize, cx: &App) -> AnyElement {
    let [train, status, next] = TRAIN_COLUMNS;
    let entity = panel.session.clone();
    let handle = panel.trains_scroll.clone();
    let scrolls = handle.clone();
    let body = uniform_list("train-rows", count, {
        let panel = panel.entity.clone();
        move |range, _, cx| {
            let Some(view) = entity.read(cx).view.clone() else {
                return Vec::new();
            };
            range
                .filter_map(|at| view.trains.get(at))
                .filter_map(|train| Some(row(train, &entity, &panel.upgrade()?, cx)))
                .collect()
        }
    })
    .track_scroll(&handle)
    .size_full();
    let head = columns()
        .flex_none()
        .py_1()
        .text_size(px(10.))
        .line_height(px(14.))
        .text_color(cx.theme().muted_foreground)
        .child(train_column().child(train))
        .child(status_column().child(status))
        .child(next_column().child(next));
    let area = keep_wheel(div(), move || {
        scrolls.0.borrow().base_handle.max_offset().y > px(0.)
    });
    container()
        .child(head)
        .child(
            area.relative()
                .flex_1()
                .min_h_0()
                .child(body)
                .vertical_scrollbar(&handle),
        )
        .into_any_element()
}
