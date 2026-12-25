//! The floating tutorial card overlay.

use gpui_kit::{
    ClickEvent,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_session::saves::AppMode;

use crate::{side_panel, tutorial::ActiveTutorialCard};

const VERY_NARROW_WIDTH: Pixels = px(784.);

pub type TutorialClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Click handlers wired by the shell for the active tutorial card's buttons.
pub struct TutorialCardActions {
    pub on_next: TutorialClickHandler,
    pub on_finish: TutorialClickHandler,
    pub on_restart: TutorialClickHandler,
    pub on_end: TutorialClickHandler,
}

/// Renders the floating tutorial card over the map viewport.
///
/// why: normally sits beside the pan pad, clear of the side panel. In narrow
/// timetable mode the wide panel leaves only a strip on the left, so the card
/// moves above the pan pad or to the top-left of that strip.
pub fn tutorial_card(
    active: &ActiveTutorialCard,
    mode: AppMode,
    window: &Window,
    actions: TutorialCardActions,
    cx: &App,
) -> AnyElement {
    let viewport_width = window.viewport_size().width;
    let narrow = side_panel::is_narrow(window);
    let narrow_timetable = mode == AppMode::Timetable && narrow;
    let very_narrow_timetable = narrow_timetable && viewport_width < VERY_NARROW_WIDTH;

    let card = &active.card;
    let step_label = format!("Step {} of {}", card.step, active.total_steps);

    let mut buttons: Vec<AnyElement> = Vec::new();
    if card.can_next && !card.stuck {
        buttons.push(
            Button::new("tutorial-next")
                .primary()
                .xsmall()
                .label("Next")
                .on_click(actions.on_next)
                .into_any_element(),
        );
    }
    if card.step == active.total_steps && !card.stuck {
        buttons.push(
            Button::new("tutorial-finish")
                .primary()
                .xsmall()
                .label(active.finish_label)
                .on_click(actions.on_finish)
                .into_any_element(),
        );
    }
    if card.can_restart {
        let button = Button::new("tutorial-restart")
            .xsmall()
            .label("Start again")
            .on_click(actions.on_restart);
        let button = if card.stuck {
            button.primary()
        } else {
            button.outline()
        };
        buttons.push(button.into_any_element());
    }
    buttons.push(
        Button::new("tutorial-end")
            .ghost()
            .xsmall()
            .label("End tutorial")
            .on_click(actions.on_end)
            .into_any_element(),
    );

    let container = div()
        .id("tutorial-card")
        .aria_label("Tutorial")
        .absolute()
        .occlude()
        .flex()
        .flex_col()
        .gap_2()
        .rounded_xl()
        .border_1()
        .border_color(cx.theme().primary.opacity(0.4))
        .bg(cx.theme().background.opacity(0.95))
        .p_3()
        .text_xs()
        .shadow_sm();

    let container = if very_narrow_timetable {
        container
            .bottom(px(112.))
            .left_2()
            .w((viewport_width - px(16.)).max(px(0.)).min(px(176.)))
    } else if narrow_timetable {
        container
            .top_16()
            .left_4()
            .w((viewport_width - px(32.)).max(px(0.)).min(px(224.)))
    } else {
        let max_width = if narrow { px(256.) } else { px(300.) };
        container
            .bottom_4()
            .left(px(144.))
            .w((viewport_width - px(160.)).max(px(0.)).min(max_width))
    };

    container
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .id("tutorial-step")
                        .aria_label(step_label.clone())
                        .text_size(px(10.))
                        .text_color(cx.theme().muted_foreground)
                        .child(step_label)
                        .test_support(),
                )
                .child(
                    div()
                        .id("tutorial-title")
                        .aria_label(card.title)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(card.title)
                        .test_support(),
                )
                .child(
                    div()
                        .id("tutorial-text")
                        .aria_label(card.text.clone())
                        .child(card.text.clone())
                        .test_support(),
                ),
        )
        .child(div().flex().flex_wrap().gap_1().children(buttons))
        .test_support()
        .into_any_element()
}
