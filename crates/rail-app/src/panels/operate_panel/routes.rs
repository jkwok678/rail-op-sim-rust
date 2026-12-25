//! Which kind of route the next clicks make, and the panel's notice.

use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonCustomVariant, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_session::{
    operate_panel::{
        CALLING_ON, CALLING_ON_TITLE, CANCEL_ROUTES, ROUTE_KIND_GROUP, ROUTE_KINDS, RouteState,
        SET_ALL, SET_ALL_TITLE, Swatch, route_controls,
    },
    session::Session,
    shortcuts::ShortcutId,
};
use rail_sim::types::RouteKind;

use super::{Ink, act, button, ghost, ink, keyed};
use crate::commands::Command;

/// why: the colours RailOS draws for each route kind, as the web app gives them.
fn swatch(swatch: Swatch) -> Div {
    let hex = match swatch {
        Swatch::Sky => 0x0000_a6f4,
        Swatch::Emerald => 0x0000_bc7d,
        Swatch::Red => 0x00fb_2c36,
        Swatch::Fuchsia => 0x00ed_6aff,
    };
    div().flex_none().size_2().rounded_full().bg(rgb(hex))
}

fn kind_key(kind: RouteKind) -> ShortcutId {
    match kind {
        RouteKind::Auto => ShortcutId::RouteAuto,
        RouteKind::Preferred => ShortcutId::RoutePreferred,
        RouteKind::Unrestricted => ShortcutId::RouteUnrestricted,
    }
}

fn pressed(button: Button, on: bool) -> Button {
    if on {
        button.secondary()
    } else {
        button.ghost()
    }
}

pub(super) fn controls(entity: &Entity<Session>, session: &Session, cx: &App) -> impl IntoElement {
    let controls = route_controls(
        session.view.as_deref(),
        session.status,
        RouteState {
            route_kind: session.route_kind,
            cancel_armed: session.cancel_armed,
            call_on_armed: session.call_on_armed,
            route_started: session.route_start.is_some(),
        },
    );
    let kinds = ROUTE_KINDS.iter().map(|&(kind, label, colour)| {
        let active = controls.active_kind == Some(kind);
        pressed(button(label), active)
            .toggled(active)
            .tooltip(Command::Key(kind_key(kind)).tooltip())
            .disabled(!controls.kinds_enabled)
            .child(swatch(colour))
            .child(label)
            .on_click(act(entity, move |session| session.choose_route_kind(kind)))
    });
    let danger = cx.theme().danger;
    let cancel = if controls.cancel_pressed {
        button("cancel-route").custom(
            ButtonCustomVariant::new(cx)
                .color(danger.opacity(0.15))
                .foreground(danger)
                .hover(danger.opacity(0.25))
                .active(danger.opacity(0.3)),
        )
    } else {
        ghost("cancel-route")
    };
    let call_on = if controls.call_on_pressed {
        button("call-on").secondary()
    } else {
        button("call-on").outline()
    };
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_1p5()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .id("route-kinds")
                .aria_label(ROUTE_KIND_GROUP)
                .flex()
                .flex_wrap()
                .gap_1()
                .children(kinds)
                .child(
                    cancel
                        .toggled(controls.cancel_pressed)
                        .icon(IconName::Ban)
                        .label(CANCEL_ROUTES)
                        .tooltip(Command::Key(ShortcutId::RouteCancel).tooltip())
                        .disabled(!controls.kinds_enabled)
                        .on_click(act(entity, Session::toggle_route_cancel)),
                )
                .test_support(),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(
                    button("set-all")
                        .outline()
                        .tooltip(keyed(SET_ALL_TITLE, ShortcutId::RouteAutoAll))
                        .disabled(!controls.set_all_enabled)
                        .child(swatch(Swatch::Sky))
                        .child(SET_ALL)
                        .on_click(act(entity, Session::set_all_auto_routes)),
                )
                .child(
                    call_on
                        .toggled(controls.call_on_pressed)
                        .tooltip(CALLING_ON_TITLE)
                        .disabled(!controls.call_on_enabled)
                        .child(swatch(Swatch::Fuchsia))
                        .child(CALLING_ON)
                        .on_click(act(entity, Session::toggle_call_on)),
                ),
        )
        .child(
            div()
                .id("route-hint")
                .aria_label(controls.hint)
                .text_size(px(10.))
                .line_height(px(14.))
                .text_color(cx.theme().muted_foreground)
                .child(controls.hint)
                .test_support(),
        )
}

pub(super) fn notice(notice: String, cx: &App) -> impl IntoElement + use<> {
    let amber = rgb(0x00fe_9a00);
    div()
        .id("notice")
        .aria_label(notice.clone())
        .flex_none()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(Hsla::from(amber).opacity(0.1))
        .text_color(ink(Ink::Amber, cx))
        .child(notice)
        .test_support()
}
