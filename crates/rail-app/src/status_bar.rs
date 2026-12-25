//! The bar along the bottom: the state of the track, the clock, and what is always to hand.

use gpui_kit::{
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::DropdownMenu as _,
    },
    prelude::*,
    *,
};
use rail_core::timetable::{Cell, format_sim_time};
use rail_session::{
    documents::{ConnectivityTone, describe_connectivity, problem_cells},
    operate_text::{run_label, speed_label},
    shortcuts::ShortcutId,
};

use crate::{
    commands::{Command, Run},
    settings::{ThemeChoice, Toggle},
    shell::Shell,
};

/// `shown` is the problem last gone to.
pub fn status_bar(
    shell: &Shell,
    shown: Option<Cell>,
    focus: FocusHandle,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let app = shell.app().read(cx);
    let settings = *app.settings();
    let pill = shell.track_state(app).map(|(map, report)| {
        let pill = describe_connectivity(map, report, shown);
        let cells = if report.complete {
            Vec::new()
        } else {
            problem_cells(map, report)
        };
        let at = shown.and_then(|shown| cells.iter().position(|&cell| cell == shown));
        let next = cells
            .get(at.map_or(0, |at| (at + 1) % cells.len().max(1)))
            .copied();
        (pill, next)
    });
    let clock = app
        .session()
        .and_then(|session| session.read(cx).view.clone())
        .map(|view| {
            format!(
                "\u{b7} {} {} \u{2014} {}",
                format_sim_time(view.time, true),
                speed_label(view.speed),
                run_label(Some(view.run))
            )
        });
    let theme = cx.theme();
    let pill = pill.map(|(pill, next)| {
        let colour = match pill.tone {
            ConnectivityTone::Muted => theme.muted_foreground,
            ConnectivityTone::Complete => theme.green,
            ConnectivityTone::Warning => theme.warning,
        };
        div()
            .id("track-state")
            .aria_label(pill.label.clone())
            .flex()
            .items_center()
            .gap_1p5()
            .child(div().size_1p5().rounded_full().bg(colour))
            .child(pill.label)
            .when_some(next, |this, next| {
                this.cursor_pointer()
                    .on_click(cx.listener(move |shell, _, _, cx| shell.show_problem(next, cx)))
            })
            .test_support()
    });

    let small = |id: &'static str| Button::new(id).ghost().xsmall();
    let run = |id: &'static str, command: Command, cx: &mut Context<Shell>| {
        Button::new(id)
            .ghost()
            .xsmall()
            .tooltip(command.tooltip())
            .on_click(cx.listener(move |shell, _, window, cx| shell.run(command, window, cx)))
    };
    let home = small("home")
        .label("Home")
        .on_click(cx.listener(|shell, _, _, cx| {
            shell
                .app()
                .update(cx, |app, cx| app.set_home_open(true, cx));
        }));
    // why: saves are worth opening before there is a session, which the key for saving needs.
    let saves = small("saves")
        .label("Saves")
        .on_click(cx.listener(|shell, _, _, cx| {
            shell
                .app()
                .update(cx, |app, cx| app.set_saves_open(true, cx));
        }));
    let keys = run("shortcuts", Command::Key(ShortcutId::Help), cx).label("Shortcuts");
    let menu = small("settings")
        .icon(IconName::Settings)
        .tooltip("Settings")
        .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
            let mut menu = menu.action_context(focus.clone());
            // why: the flashing is switched by the warning lights' own button.
            for toggle in Toggle::ALL
                .into_iter()
                .filter(|&toggle| toggle != Toggle::FlashWarnings)
            {
                menu = menu.menu_with_check(
                    toggle.label(),
                    settings.is_on(toggle),
                    Box::new(Run(Command::Toggle(toggle))),
                );
            }
            menu = menu.separator();
            for choice in ThemeChoice::ALL {
                menu = menu.menu_with_check(
                    choice.label(),
                    settings.theme == choice,
                    Box::new(Run(Command::Theme(choice))),
                );
            }
            menu
        });
    let dark = cx.theme().is_dark();
    let other = if dark {
        ThemeChoice::Light
    } else {
        ThemeChoice::Dark
    };
    let switch = run("theme", Command::Theme(other), cx)
        .icon(if dark { IconName::Sun } else { IconName::Moon })
        .tooltip(if dark {
            "Switch to light mode"
        } else {
            "Switch to dark mode"
        });

    let theme = cx.theme();
    div()
        .id("status-bar")
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_3()
        .h_7()
        .px_3()
        .border_t_1()
        .border_color(theme.status_bar_border)
        .bg(theme.status_bar)
        .text_size(px(11.))
        .text_color(theme.muted_foreground)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .children(pill)
                .children(clock.map(|clock| {
                    div()
                        .id("clock")
                        .aria_label(clock.clone())
                        .child(clock)
                        .test_support()
                })),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .child(home)
                .child(saves)
                .child(keys)
                .child(menu)
                .child(switch),
        )
}
