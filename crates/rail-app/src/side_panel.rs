//! The panel at the right of the map.

use gpui_kit::{
    ClickEvent,
    component::{ActiveTheme as _, IconName, Selectable as _, Sizable as _, button::Button},
    prelude::*,
    *,
};

/// why: a narrower window has no room to dock the panel, so there it lies over the map and can be hidden.
const DOCKED_FROM: Pixels = px(1024.);

pub fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width < DOCKED_FROM
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Operate,
    Timetable,
}

impl Panel {
    fn width(self) -> Pixels {
        match self {
            Self::Operate => px(384.),
            Self::Timetable => px(544.),
        }
    }

    fn label(self, shown: bool) -> &'static str {
        match (self, shown) {
            (Self::Operate, true) => "Hide operate panel",
            (Self::Operate, false) => "Show operate panel",
            (Self::Timetable, true) => "Hide timetable",
            (Self::Timetable, false) => "Show timetable",
        }
    }
}

/// The panel with `content` in it, and in a narrow window the button that hides it.
pub fn side_panel<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    which: Panel,
    content: AnyView,
    narrow: bool,
    shown: bool,
    toggle: F,
    cx: &App,
) -> impl IntoElement + use<F> {
    let label = which.label(shown);
    let panel = div()
        .id("side-panel")
        .flex()
        .flex_col()
        .flex_none()
        .w(which.width())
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

/// Says what a narrow window's hidden panel is waiting for. A touch screen has no Escape key.
pub fn cell_pick_notice<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    cancel: F,
    cx: &App,
) -> AnyElement {
    const TEXT: &str = "Click the map to pick a square";
    div()
        .id("cell-pick")
        .aria_label(TEXT)
        .occlude()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_1p5()
        .rounded_xl()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .shadow_sm()
        .text_xs()
        .child(TEXT)
        .child(
            Button::new("cell-pick-cancel")
                .outline()
                .xsmall()
                .label("Cancel")
                .on_click(cancel),
        )
        .test_support()
        .into_any_element()
}
