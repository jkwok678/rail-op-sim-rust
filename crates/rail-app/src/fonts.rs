//! The bundled fonts, so that text is the same width on every system.

use std::borrow::Cow;

use gpui_kit::{App, Result, component::Theme};

/// The interface and the map's labels.
pub const UI_FAMILY: &str = "Barlow";
/// Headcodes. Monospaced.
pub const HEADCODE_FAMILY: &str = "JetBrains Mono";

pub const HEADCODE_FONT: &[u8] =
    include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Bold.ttf");

const UI_FONTS: [&[u8]; 4] = [
    include_bytes!("../../../assets/fonts/barlow/Barlow-Regular.ttf"),
    include_bytes!("../../../assets/fonts/barlow/Barlow-Bold.ttf"),
    include_bytes!("../../../assets/fonts/barlow/Barlow-Italic.ttf"),
    include_bytes!("../../../assets/fonts/barlow/Barlow-BoldItalic.ttf"),
];

/// Call once, after `gpui_kit::init`.
pub fn register(cx: &mut App) -> Result<()> {
    let fonts = UI_FONTS
        .into_iter()
        .chain([HEADCODE_FONT])
        .map(Cow::Borrowed)
        .collect();
    cx.text_system().add_fonts(fonts)?;
    let theme = Theme::global_mut(cx);
    theme.font_family = UI_FAMILY.into();
    theme.mono_font_family = HEADCODE_FAMILY.into();
    Ok(())
}
