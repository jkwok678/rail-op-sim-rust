//! The panel at the right of the map.

use gpui_kit::{
    ClickEvent,
    component::{ActiveTheme as _, IconName, Selectable as _, button::Button},
    prelude::*,
    *,
};

const WIDTH: Pixels = px(384.);
/// why: a narrower window has no room to dock the panel, so there it lies over the map and can be hidden.
const DOCKED_FROM: Pixels = px(1024.);

pub fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width < DOCKED_FROM
}

/// The panel with `content` in it, and in a narrow window the button that hides it.
pub fn side_panel<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    content: AnyView,
    narrow: bool,
    hidden: bool,
    toggle: F,
    cx: &App,
) -> impl IntoElement + use<F> {
    let shown = !(narrow && hidden);
    let label = if shown {
        "Hide operate panel"
    } else {
        "Show operate panel"
    };
    let panel = div()
        .id("side-panel")
        .flex()
        .flex_col()
        .flex_none()
        .w(WIDTH)
        .max_w_full()
        .h_full()
        .min_h_0()
        .border_l_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(content)
        .test_support();
    div()
        .flex_none()
        .h_full()
        .when(narrow, |this| this.absolute().top_0().right_0())
        .when(shown, |this| {
            this.child(panel.when(narrow, |panel| panel.pt_12().occlude()))
        })
        .when(narrow, |this| {
            this.child(
                div().absolute().right_2().top_3().occlude().child(
                    Button::new("side-panel-toggle")
                        .outline()
                        .selected(shown)
                        .icon(if shown {
                            IconName::PanelRightClose
                        } else {
                            IconName::PanelRightOpen
                        })
                        .label(label)
                        .on_click(toggle),
                ),
            )
        })
}
