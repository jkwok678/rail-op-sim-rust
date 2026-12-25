//! The clock, run and pause, the speed and the jumps.

use std::rc::Rc;

use gpui_kit::{
    component::{ActiveTheme as _, Disableable as _, IconName, button::ButtonVariants as _},
    prelude::*,
    *,
};
use rail_session::{
    operate_panel::{
        JUMP_RESET, JUMP_SET, JUMP_TITLE, JUMPS, clock_controls, jump_preview, jump_shown,
    },
    operate_text::run_label,
    session::Session,
    shortcuts::ShortcutId,
};
use rail_sim::clock::SpeedStep;

use super::{OperatePanel, act, button, ghost};
use crate::{commands::Command, fonts};

pub(super) fn jump_allowed(session: &Session) -> bool {
    jump_shown(session.view.as_deref(), session.status)
}

fn speed_button(
    entity: &Entity<Session>,
    id: &'static str,
    step: SpeedStep,
    enabled: bool,
) -> impl IntoElement {
    let (icon, name, key) = match step {
        SpeedStep::Slower => (IconName::Minus, "Slower", ShortcutId::OperateSlower),
        SpeedStep::Faster => (IconName::Plus, "Faster", ShortcutId::OperateFaster),
    };
    ghost(id)
        .w_6()
        .px_0()
        .flex_none()
        .icon(icon)
        .accessibility_label(name)
        .tooltip(Command::Key(key).tooltip())
        .disabled(!enabled)
        .on_click(act(entity, move |session| session.change_speed(step)))
}

pub(super) fn controls(entity: &Entity<Session>, session: &Session, cx: &App) -> impl IntoElement {
    let view = session.view.as_deref();
    let clock = clock_controls(view, session.status);
    let label = run_label(view.map(|view| view.run));
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("clock-time")
                        .aria_label(clock.time.clone())
                        .font_family(fonts::HEADCODE_FAMILY)
                        .text_size(px(18.))
                        .line_height(px(28.))
                        .child(clock.time)
                        .test_support(),
                )
                .child(
                    div()
                        .id("run-state")
                        .aria_label(label)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(cx.theme().muted_foreground)
                        .child(label)
                        .test_support(),
                ),
        )
        .child(speed_button(
            entity,
            "slower",
            SpeedStep::Slower,
            clock.enabled,
        ))
        .child(
            div()
                .id("clock-speed")
                .aria_label(clock.speed.clone())
                .flex_none()
                .w_10()
                .text_center()
                .child(clock.speed)
                .test_support(),
        )
        .child(speed_button(
            entity,
            "faster",
            SpeedStep::Faster,
            clock.enabled,
        ))
        .child(
            button("run-pause")
                .primary()
                .h_7()
                .w(px(76.))
                .flex_none()
                .icon(if clock.running {
                    IconName::Pause
                } else {
                    IconName::Play
                })
                .label(clock.run_label)
                .tooltip(Command::Key(ShortcutId::OperateRunPause).tooltip())
                .disabled(!clock.enabled)
                .on_click(act(entity, Session::run_or_pause)),
        )
}

/// why: the clock cannot go back once it has moved, so the jump is built up
/// here, where Reset can still undo it as in RailOS.
pub(super) fn jump(
    panel: &Rc<Entity<OperatePanel>>,
    entity: &Entity<Session>,
    session: &Session,
    state: &OperatePanel,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    if !jump_allowed(session) {
        return None;
    }
    let set = |minutes: fn(u32, u32) -> u32, by: u32| {
        let panel = Rc::clone(panel);
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            panel.update(cx, |panel, cx| {
                panel.jump_minutes = minutes(panel.jump_minutes, by);
                cx.notify();
            });
        }
    };
    let preview = jump_preview(session.view.as_deref(), state.jump_minutes);
    let minutes = state.jump_minutes;
    let row = div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex_1()
                .text_color(cx.theme().muted_foreground)
                .child(JUMP_TITLE),
        )
        .children(JUMPS.iter().map(|jump| {
            button(jump.label)
                .outline()
                .label(jump.label)
                .accessibility_label(jump.name)
                .on_click(set(u32::saturating_add, jump.minutes))
        }));
    Some(row.children(preview.map(|preview| {
        let entity = entity.clone();
        let panel = Rc::clone(panel);
        div()
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("jump-preview")
                    .aria_label(preview.clone())
                    .flex_1()
                    .child(preview)
                    .test_support(),
            )
            .child(
                ghost("jump-reset")
                    .label(JUMP_RESET)
                    .on_click(set(|_, _| 0, 0)),
            )
            .child(
                button("jump-set")
                    .primary()
                    .label(JUMP_SET)
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |session, cx| {
                            session.jump_clock(f64::from(minutes));
                            cx.notify();
                        });
                        panel.update(cx, |panel, cx| {
                            panel.jump_minutes = 0;
                            cx.notify();
                        });
                    }),
            )
    })))
}
