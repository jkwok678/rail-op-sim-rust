//! The boxes in the middle of the window, which nothing gets past.

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Disableable as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::Input,
    },
    prelude::*,
    *,
};
use rail_session::{
    dialog_text::{
        KEEP_ROUTE, LOCK_DESCRIPTION, LOCK_ROUTE, LOCK_TITLE, MESSAGE_OK, MessageDialog,
    },
    session::{Session, TrainDialogKind},
    train_dialogs::{
        ACTION_LIST_LABEL, CANCEL, CLEAR, NO_LATER_ACTIONS, TrainDialogText, has_note,
        train_dialog_text,
    },
};

use super::{Dialogs, choices, message_of, train_in};
use crate::fonts;

/// The two widths of the web app's boxes.
const WIDE: f32 = 448.0;
const NARROW: f32 = 384.0;
const LIST_HEIGHT: f32 = 240.0;
const TIME_WIDTH: f32 = 96.0;

struct Contents {
    /// What a screen reader calls the box.
    name: SharedString,
    title: AnyElement,
    description: SharedString,
    width: f32,
    body: Option<AnyElement>,
    buttons: Vec<AnyElement>,
}

impl Dialogs {
    fn modal(&self, contents: Contents, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let close = Button::new("dialog-close")
            .ghost()
            .small()
            .icon(IconName::Close)
            .accessibility_label("Close")
            .track_focus(&self.close)
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
        let card = div()
            .id("dialog")
            .relative()
            .occlude()
            .w(px(contents.width))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .border_1()
            .border_color(theme.foreground.opacity(0.1))
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_xs()
            .shadow_lg()
            .role(Role::Dialog)
            .aria_label(contents.name)
            .on_action(cx.listener(Self::on_run))
            // why: a press on the box is not one beside it.
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pr_8()
                    .child(contents.title)
                    .child(
                        div()
                            .id("dialog-description")
                            .aria_label(contents.description.clone())
                            .line_height(relative(1.6))
                            .text_color(theme.muted_foreground)
                            .child(contents.description)
                            .test_support(),
                    ),
            )
            .children(contents.body)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .children(contents.buttons),
            )
            // why: last, so that Tab reaches it last, as in the web app.
            .child(div().absolute().top_2().right_2().child(close))
            .test_support()
            .focus_trap("dialog", &self.focus);
        div()
            .id("dialog-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(black().opacity(0.1))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.prevent_default();
                    this.cancel(cx);
                }),
            )
            .child(card)
            .into_any_element()
    }

    pub(super) fn message(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(MessageDialog { id, title, text }) = message_of(self.session.read(cx)) else {
            return div().absolute().into_any_element();
        };
        let ok = Button::new("message-ok")
            .primary()
            .small()
            .label(MESSAGE_OK)
            .track_focus(&self.confirm)
            .on_click(cx.listener(move |this, _, _, cx| this.acknowledge(id, cx)));
        let contents = Contents {
            name: title.into(),
            title: heading(title).into_any_element(),
            description: text.into(),
            width: WIDE,
            body: None,
            buttons: vec![ok.into_any_element()],
        };
        self.modal(contents, cx)
    }

    pub(super) fn lock_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let keep = Button::new("lock-keep")
            .outline()
            .small()
            .label(KEEP_ROUTE)
            .track_focus(&self.cancel)
            .on_click(cx.listener(|this, _, _, cx| this.act(cx, Session::keep_route)));
        let lock = Button::new("lock-route")
            .danger()
            .small()
            .label(LOCK_ROUTE)
            .track_focus(&self.confirm)
            .on_click(cx.listener(|this, _, _, cx| this.act(cx, Session::lock_route)));
        let contents = Contents {
            name: LOCK_TITLE.into(),
            title: heading(LOCK_TITLE).into_any_element(),
            description: LOCK_DESCRIPTION.into(),
            width: WIDE,
            body: None,
            buttons: vec![keep.into_any_element(), lock.into_any_element()],
        };
        self.modal(contents, cx)
    }

    pub(super) fn train_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let session = self.session.read(cx);
        let Some(of) = self.form.as_ref().map(|form| form.of) else {
            return div().absolute().into_any_element();
        };
        let Some(train) = train_in(session, of.train_id) else {
            return div().absolute().into_any_element();
        };
        let text = train_dialog_text(of.kind, train);
        let noted = has_note(train);
        let enabled = self.command(cx).is_some();
        let TrainDialogText {
            title,
            headcode,
            description,
            confirm,
            destructive,
        } = text;

        let (width, body) = match of.kind {
            TrainDialogKind::SkipActions | TrainDialogKind::SetActionReminder => {
                (WIDE, Some(self.action_list(window, cx)))
            }
            TrainDialogKind::BecomeNewService => (WIDE, None),
            TrainDialogKind::RemoveTrain => (NARROW, None),
            TrainDialogKind::SetReminder => (
                NARROW,
                self.form
                    .as_ref()
                    .and_then(|form| form.note.as_ref())
                    .map(|note| Input::new(note).small().into_any_element()),
            ),
        };

        let mut buttons = Vec::new();
        if of.kind == TrainDialogKind::SetReminder && noted {
            buttons.push(
                Button::new("dialog-clear")
                    .ghost()
                    .small()
                    .label(CLEAR)
                    .track_focus(&self.clear)
                    .on_click(cx.listener(|this, _, _, cx| this.clear_note(cx)))
                    .into_any_element(),
            );
        }
        buttons.push(
            Button::new("dialog-cancel")
                .outline()
                .small()
                .label(CANCEL)
                .track_focus(&self.cancel)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
        );
        let button = Button::new("dialog-confirm")
            .small()
            .label(confirm)
            .disabled(!enabled)
            .track_focus(&self.confirm)
            .on_click(cx.listener(|this, _, _, cx| this.submit(cx)));
        let button = if destructive {
            button.danger()
        } else {
            button.primary()
        };
        buttons.push(button.into_any_element());

        let contents = Contents {
            name: format!("{title} \u{2014} {headcode}").into(),
            title: heading(format!("{title} \u{2014} "))
                .flex()
                .flex_wrap()
                .whitespace_nowrap()
                .gap_1()
                .child(div().font_family(fonts::HEADCODE_FAMILY).child(headcode))
                .into_any_element(),
            description: description.into(),
            width,
            body,
            buttons,
        };
        self.modal(contents, cx)
    }

    fn action_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(form) = &self.form else {
            return div().into_any_element();
        };
        let (of, picked, scroll) = (form.of, form.picked, form.scroll.clone());
        let choices = choices(self.session.read(cx), of);
        self.row_handles(choices.len(), cx);
        if let Some(at) = self.rows.iter().position(|row| row.is_focused(window)) {
            scroll.scroll_to_item(at);
        }
        let theme = cx.theme();
        let list = div()
            .id("dialog-actions")
            .role(Role::ListBox)
            .aria_label(ACTION_LIST_LABEL)
            .max_h(px(LIST_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .flex()
            .flex_col()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .p_1();
        if choices.is_empty() {
            return list
                .child(
                    div()
                        .p_2()
                        .text_color(theme.muted_foreground)
                        .child(NO_LATER_ACTIONS),
                )
                .into_any_element();
        }
        let rows = choices
            .into_iter()
            .zip(&self.rows)
            .enumerate()
            .map(|(at, (choice, focus))| {
                let (action, departure) = (choice.action, choice.departure);
                let selected = picked == Some((action, departure));
                let (accent, muted) = (theme.accent, theme.muted.opacity(0.6));
                let ring = theme.ring;
                div()
                    .id(("dialog-action", at))
                    .role(Role::ListBoxOption)
                    .aria_label(SharedString::from(format!(
                        "{} {}",
                        choice.time, choice.label
                    )))
                    .aria_selected(selected)
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded_sm()
                    .border_1()
                    .border_color(transparent_black())
                    .track_focus(focus)
                    .focus_visible(move |style| style.border_color(ring))
                    .map(|row| {
                        if selected {
                            row.bg(accent)
                                .text_color(theme.accent_foreground)
                                .font_weight(FontWeight::MEDIUM)
                        } else {
                            row.hover(move |style| style.bg(muted))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.pick(action, departure, cx)))
                    .child(
                        div()
                            .w(px(TIME_WIDTH))
                            .flex_shrink_0()
                            .font_family(fonts::HEADCODE_FAMILY)
                            .text_color(theme.muted_foreground)
                            .child(choice.time),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(choice.label))
                    .test_support()
            });
        list.children(rows).into_any_element()
    }
}

fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}
