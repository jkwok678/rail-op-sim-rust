//! What floats over the map: opening, panning and zooming.

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        slider::Slider,
    },
    prelude::*,
    *,
};
use rail_session::{saves::AppMode, shortcuts::ShortcutId};

use super::Shell;
use crate::{
    commands::{Command, Pan},
    platform,
};

/// How far one press of a pan button moves the map, in points.
pub const PAN_BUTTON_STEP: f64 = 160.0;

fn card(cx: &App) -> Div {
    div()
        .absolute()
        .flex()
        .items_center()
        .gap_1()
        .p_1()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background.opacity(0.9))
        .shadow_sm()
        .occlude()
}

fn run_button(id: &'static str, command: Command, cx: &mut Context<Shell>) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .tooltip(command.tooltip())
        .on_click(cx.listener(move |shell, _, window, cx| shell.run(command, window, cx)))
}

/// why: loading would swap the map under the running session, so it is dead while operating.
pub(super) fn open_bar(mode: AppMode, cx: &mut Context<Shell>) -> Div {
    let operating = mode == AppMode::Operate;
    let tooltip = match mode {
        AppMode::Operate => {
            "Load \u{2014} leave operate mode to load a railway or timetable".to_owned()
        }
        AppMode::Timetable => format!(
            "Load timetable from JSON or YAML ({})",
            ShortcutId::Load.shortcut().display(platform::IS_MAC)
        ),
        AppMode::Railway => Command::Key(ShortcutId::Load).tooltip(),
    };
    let open = Button::new("open")
        .ghost()
        .small()
        .icon(IconName::FolderOpen)
        .label("Open\u{2026}")
        .tooltip(tooltip)
        .disabled(operating)
        .on_click(cx.listener(|shell, _, _, cx| shell.choose_files(cx)));
    card(cx).left_4().top_4().child(open)
}

pub(super) fn pan_pad(cx: &mut Context<Shell>) -> Div {
    let step = |id: &'static str, pan: Pan, icon: IconName| {
        Button::new(id)
            .ghost()
            .xsmall()
            .icon(icon)
            .tooltip(Command::Pan(pan).label())
            .on_click(cx.listener(move |shell, _, _, cx| shell.pan(pan, PAN_BUTTON_STEP, cx)))
    };
    let up = step("pan-up", Pan::Up, IconName::ChevronUp);
    let left = step("pan-left", Pan::Left, IconName::ChevronLeft);
    let right = step("pan-right", Pan::Right, IconName::ChevronRight);
    let down = step("pan-down", Pan::Down, IconName::ChevronDown);
    let row = || div().flex().justify_center().gap_6();
    card(cx)
        .left_4()
        .bottom_4()
        .flex_col()
        .gap_0()
        .child(row().child(up))
        .child(row().child(left).child(right))
        .child(row().child(down))
}

pub(super) fn zoom_bar(shell: &Shell, cx: &mut Context<Shell>) -> Div {
    let zoom = shell.zoom_shown;
    let slider = Slider::new(&shell.slider).horizontal().tab_stop(false);
    let map = shell.map.clone();
    let this = cx.entity().downgrade();
    // why: the map frames a railway as it is painted and says nothing, so the zoom is read back after it.
    let follow = canvas(
        |_, _, _| (),
        move |_, (), window, cx| {
            let now = map.read(cx).camera().zoom();
            if now != zoom {
                let this = this.clone();
                window.defer(cx, move |window, cx| {
                    // why: fails only once the window has gone.
                    let _ = this.update(cx, |shell, cx| shell.show_zoom(now, window, cx));
                });
            }
        },
    )
    .absolute()
    .size_0();
    let railway = shell.app().read(cx).mode() == AppMode::Railway;
    let go_home = run_button("go-home", Command::Key(ShortcutId::GoHome), cx)
        .icon(Lucide::MapPin)
        .accessibility_label(Command::Key(ShortcutId::GoHome).label());
    let set_home = railway.then(|| {
        run_button("set-home", Command::Key(ShortcutId::SetHome), cx)
            .icon(Lucide::MapPinPlus)
            .accessibility_label(Command::Key(ShortcutId::SetHome).label())
    });
    card(cx)
        .right_4()
        .bottom_4()
        .child(go_home)
        .children(set_home)
        .child(run_button("fit", Command::Key(ShortcutId::FitToView), cx).icon(IconName::Maximize))
        .child(run_button("zoom-out", Command::Key(ShortcutId::ZoomOut), cx).icon(IconName::Minus))
        .child(div().w_24().child(slider))
        .child(run_button("zoom-in", Command::Key(ShortcutId::ZoomIn), cx).icon(IconName::Plus))
        .child(
            div()
                .w_10()
                .flex()
                .justify_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("{}%", (zoom * 100.0 + 0.5).floor())),
        )
        .child(follow)
}
