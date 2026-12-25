//! The web app's colours, dark and light, as the component library's theme.

use std::rc::Rc;

use gpui_kit::{
    App, Result, Window,
    component::{Theme, ThemeMode, ThemeSet},
};

use crate::{fonts, settings::ThemeChoice};

const LIGHT: &[(&str, &str)] = &[
    ("background", "#ffffff"),
    ("foreground", "#0a0a0a"),
    ("popover.background", "#ffffff"),
    ("popover.foreground", "#0a0a0a"),
    ("primary.background", "#171717"),
    ("primary.hover.background", "#171717e6"),
    ("primary.active.background", "#171717cc"),
    ("primary.foreground", "#fafafa"),
    ("secondary.background", "#f5f5f5"),
    ("secondary.hover.background", "#ebebeb"),
    ("secondary.active.background", "#e5e5e5"),
    ("secondary.foreground", "#171717"),
    ("muted.background", "#f5f5f5"),
    ("muted.foreground", "#737373"),
    ("accent.background", "#f5f5f5"),
    ("accent.foreground", "#171717"),
    ("danger.background", "#e7000b"),
    ("danger.foreground", "#fafafa"),
    ("warning.background", "#e17100"),
    ("warning.foreground", "#fafafa"),
    ("border", "#e5e5e5"),
    ("input.border", "#e5e5e5"),
    ("ring", "#a1a1a1"),
    ("caret", "#0a0a0a"),
    ("title_bar.background", "#ffffff"),
    ("status_bar.background", "#f5f5f54d"),
    ("status_bar.border", "#e5e5e5"),
    ("slider.background", "#171717"),
    ("slider.thumb.background", "#ffffff"),
];

const DARK: &[(&str, &str)] = &[
    ("background", "#0a0a0a"),
    ("foreground", "#fafafa"),
    ("popover.background", "#171717"),
    ("popover.foreground", "#fafafa"),
    ("primary.background", "#e5e5e5"),
    ("primary.hover.background", "#e5e5e5e6"),
    ("primary.active.background", "#e5e5e5cc"),
    ("primary.foreground", "#171717"),
    ("secondary.background", "#262626"),
    ("secondary.hover.background", "#333333"),
    ("secondary.active.background", "#404040"),
    ("secondary.foreground", "#fafafa"),
    ("muted.background", "#262626"),
    ("muted.foreground", "#a1a1a1"),
    ("accent.background", "#262626"),
    ("accent.foreground", "#fafafa"),
    ("danger.background", "#ff6467"),
    ("danger.foreground", "#fafafa"),
    ("warning.background", "#ffb900"),
    ("warning.foreground", "#171717"),
    ("border", "#ffffff1a"),
    ("input.border", "#ffffff26"),
    ("ring", "#737373"),
    ("caret", "#fafafa"),
    ("title_bar.background", "#0a0a0a"),
    ("status_bar.background", "#2626264d"),
    ("status_bar.border", "#ffffff1a"),
    ("slider.background", "#e5e5e5"),
    ("slider.thumb.background", "#0a0a0a"),
];

fn config(name: &str, mode: &str, colours: &[(&str, &str)]) -> serde_json::Value {
    let colours: serde_json::Map<String, serde_json::Value> = colours
        .iter()
        .map(|&(key, value)| (key.to_owned(), value.into()))
        .collect();
    serde_json::json!({
        "name": name,
        "mode": mode,
        "font.family": fonts::UI_FAMILY,
        "mono_font.family": fonts::HEADCODE_FAMILY,
        "radius": 8,
        "radius.lg": 10,
        "colors": colours,
    })
}

/// Puts the colours in place for both modes, keeping the mode there is.
pub fn init(cx: &mut App) -> Result<()> {
    let set: ThemeSet = serde_json::from_value(serde_json::json!({
        "name": "rail-op-sim",
        "themes": [
            config("rail-op-sim light", "light", LIGHT),
            config("rail-op-sim dark", "dark", DARK),
        ],
    }))?;
    for config in set.themes {
        let dark = config.mode.is_dark();
        let theme = Theme::global_mut(cx);
        if dark {
            theme.dark_theme = Rc::new(config);
        } else {
            theme.light_theme = Rc::new(config);
        }
    }
    let mode = Theme::global(cx).mode;
    Theme::change(mode, None, cx);
    Ok(())
}

/// Shows the chosen colours, asking the system which if it is to be followed.
pub fn apply(choice: ThemeChoice, window: Option<&mut Window>, cx: &mut App) {
    match choice {
        ThemeChoice::System => Theme::sync_system_appearance(window, cx),
        ThemeChoice::Light => Theme::change(ThemeMode::Light, window, cx),
        ThemeChoice::Dark => Theme::change(ThemeMode::Dark, window, cx),
    }
}
