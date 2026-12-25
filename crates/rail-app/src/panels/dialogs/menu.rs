//! The menu of a train, where the pointer was.

use gpui_kit::{
    base::Button,
    component::{ActiveTheme as _, separator::Separator},
    prelude::*,
    *,
};
use rail_session::{
    session::TrainMenuState,
    train_menu::{MENU_WIDTH, train_menu_header},
};

use super::{Dialogs, menu_items, train_in};
use crate::fonts;

const EDGE: f32 = 8.0;

impl Dialogs {
    pub(super) fn menu(&mut self, menu: TrainMenuState, cx: &mut Context<Self>) -> AnyElement {
        let session = self.session.read(cx);
        let Some(train) = train_in(session, menu.train_id) else {
            return div().absolute().into_any_element();
        };
        let header = train_menu_header(train);
        let items = menu_items(session, train);
        let theme = cx.theme();

        let control = if header.signaller_control {
            let (text, amber) = if theme.is_dark() {
                (rgb(0xffd230), rgb(0xfe9a00))
            } else {
                (rgb(0xbb4d00), rgb(0xfe9a00))
            };
            div()
                .rounded_sm()
                .px_1p5()
                .py_0p5()
                .text_size(px(10.))
                .bg(Hsla::from(amber).opacity(0.15))
                .text_color(text)
                .child(header.control)
        } else {
            div().text_size(px(10.)).child(header.control)
        };

        let mut rows = Vec::new();
        let mut group = items.first().map(|item| item.group);
        for (at, (item, focus)) in items.into_iter().zip(&self.items).enumerate() {
            if group.replace(item.group) != Some(item.group) {
                rows.push(Separator::horizontal().my_1().into_any_element());
            }
            let (accent, on_accent) = (theme.accent, theme.accent_foreground);
            let wash = theme.danger.opacity(0.1);
            let row = Button::new(("train-menu-item", at))
                .role(Role::MenuItem)
                .accessibility_label(SharedString::from(item.label.clone()))
                .disabled(!item.enabled)
                .track_focus(focus)
                .w_full()
                .justify_start()
                .line_height(relative(1.4))
                .rounded_sm()
                .px_2()
                .py_1p5()
                .child(item.label);
            let row = if !item.enabled {
                row.cursor_not_allowed()
                    .text_color(theme.muted_foreground.opacity(0.45))
            } else {
                let row = row.on_click(cx.listener(move |this, _, _, cx| this.choose(at, cx)));
                if item.destructive {
                    row.text_color(theme.danger)
                        .hover(move |style| style.bg(wash))
                        .focus_visible(move |style| style.bg(wash))
                } else {
                    row.hover(move |style| style.bg(accent).text_color(on_accent))
                        .focus_visible(move |style| style.bg(accent).text_color(on_accent))
                }
            };
            rows.push(row.into_any_element());
        }

        let body = div()
            .id("train-menu")
            .role(Role::Menu)
            .aria_label(SharedString::from(header.menu_label))
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_run))
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.cancel(cx)))
            .occlude()
            .w(px(MENU_WIDTH))
            .p_1()
            .flex()
            .flex_col()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_xs()
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(
                        div()
                            .font_family(fonts::HEADCODE_FAMILY)
                            .text_color(theme.foreground)
                            .child(header.headcode),
                    )
                    .child(control),
            )
            .child(Separator::horizontal().my_1())
            .children(rows)
            .test_support();

        div()
            .absolute()
            .top_0()
            .left_0()
            .child(
                anchored()
                    .position(point(px(menu.screen_x), px(menu.screen_y)))
                    .snap_to_window_with_margin(px(EDGE))
                    .child(body),
            )
            .into_any_element()
    }
}
