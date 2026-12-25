//! Everything the window can be told to do: its name, its key and when it works.
//! The key bindings, the tooltips and the menu bar are all made from this.

use std::rc::Rc;

use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate, Result, actions};
use rail_session::{
    documents::SCENARIOS,
    shortcuts::{ShortcutId, ShortcutState, is_live},
};

use crate::{
    platform,
    settings::{ThemeChoice, Toggle},
};

/// The key context of the window.
pub const CONTEXT: &str = "Rail";
/// why: a letter typed into a field must stay a letter.
const NOT_TYPING: &str = "Rail && !Input";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pan {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// One the shortcut registry names.
    Key(ShortcutId),
    Toggle(Toggle),
    Theme(ThemeChoice),
    /// The default timetable of a scenario, by its place in [`SCENARIOS`].
    Scenario(usize),
    /// The welcome screen.
    Home,
    Restart,
    SaveLog,
    Summary,
    Pan(Pan),
    CloseWindow,
    Minimize,
    ZoomWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rail, no_json)]
pub struct Run(pub Command);

actions!(rail, [Quit]);

impl Command {
    /// The registry's entry for this, which holds its key.
    pub fn shortcut(self) -> Option<ShortcutId> {
        match self {
            Self::Key(id) => Some(id),
            Self::Toggle(toggle) => match toggle {
                Toggle::TrackInfo => Some(ShortcutId::ToggleTrackInfo),
                Toggle::TrainInfo => Some(ShortcutId::ToggleTrainInfo),
                Toggle::TrainTimetable => Some(ShortcutId::ToggleTrainTimetable),
                Toggle::LongServiceRefs
                | Toggle::SignalsOnRight
                | Toggle::WarningSound
                | Toggle::FlashWarnings => None,
            },
            Self::Theme(_)
            | Self::Scenario(_)
            | Self::Home
            | Self::Restart
            | Self::SaveLog
            | Self::Summary
            | Self::Pan(_)
            | Self::CloseWindow
            | Self::Minimize
            | Self::ZoomWindow => None,
        }
    }

    /// The name in menus and tooltips.
    pub fn label(self) -> &'static str {
        match self {
            Self::Key(ShortcutId::Load) => "Open\u{2026}",
            Self::Key(ShortcutId::Save) => "Saves\u{2026}",
            Self::Key(id) => id.shortcut().label,
            Self::Toggle(toggle) => toggle.label(),
            Self::Theme(choice) => choice.label(),
            Self::Scenario(at) => SCENARIOS
                .get(at)
                .map_or("Scenario", |scenario| scenario.name),
            Self::Home => "Home",
            Self::Restart => "Restart",
            Self::SaveLog => "Save performance log\u{2026}",
            Self::Summary => "Performance summary",
            Self::Pan(Pan::Up) => "Pan up",
            Self::Pan(Pan::Down) => "Pan down",
            Self::Pan(Pan::Left) => "Pan left",
            Self::Pan(Pan::Right) => "Pan right",
            Self::CloseWindow => "Close Window",
            Self::Minimize => "Minimize",
            Self::ZoomWindow => "Zoom",
        }
    }

    /// The name with its key, as a button's tooltip gives it.
    pub fn tooltip(self) -> String {
        match self.shortcut() {
            Some(id) => format!(
                "{} ({})",
                self.label(),
                id.shortcut().display(platform::IS_MAC)
            ),
            None => self.label().to_owned(),
        }
    }

    /// why: mirrors the buttons' disabled states, so a key cannot do what its button refuses.
    pub fn is_live(self, state: &ShortcutState) -> bool {
        match self.shortcut() {
            Some(id) => is_live(id, state),
            None => match self {
                // why: as the signalling keys, none of these may act behind a dialog.
                Self::Restart | Self::SaveLog | Self::Summary => {
                    is_live(ShortcutId::OperateLog, state)
                }
                Self::Scenario(_) | Self::Home => is_live(ShortcutId::Load, state),
                Self::Pan(_) => is_live(ShortcutId::ZoomIn, state),
                Self::Key(_)
                | Self::Toggle(_)
                | Self::Theme(_)
                | Self::CloseWindow
                | Self::Minimize
                | Self::ZoomWindow => true,
            },
        }
    }
}

/// Binds the keys. Call once, after `gpui_kit::init`.
pub fn init(cx: &mut App) -> Result<()> {
    let typing_free = Rc::new(KeyBindingContextPredicate::parse(NOT_TYPING)?);
    let anywhere = Rc::new(KeyBindingContextPredicate::parse(CONTEXT)?);
    let mut bindings: Vec<(&str, Box<dyn Action>, bool)> = Vec::new();
    let toggles = Toggle::ALL.into_iter().map(Command::Toggle);
    let keyed = ShortcutId::ALL.into_iter().map(Command::Key);
    for command in keyed.chain(toggles) {
        // why: the map draws no grid to show or hide.
        let Some(id) = command
            .shortcut()
            .filter(|&id| id != ShortcutId::ToggleGrid)
        else {
            continue;
        };
        // why: the registry's toggles are bound once, as the switch and not as the bare key.
        let switch = Toggle::ALL
            .into_iter()
            .any(|toggle| Command::Toggle(toggle).shortcut() == Some(id));
        if matches!(command, Command::Key(_)) && switch {
            continue;
        }
        // why: Escape has to leave a field to cancel what is underneath.
        bindings.push((
            id.shortcut().key,
            Box::new(Run(command)),
            id == ShortcutId::Escape,
        ));
    }
    for (keys, pan) in [
        ("up", Pan::Up),
        ("down", Pan::Down),
        ("left", Pan::Left),
        ("right", Pan::Right),
    ] {
        bindings.push((keys, Box::new(Run(Command::Pan(pan))), false));
    }
    bindings.push(("secondary-w", Box::new(Run(Command::CloseWindow)), true));
    bindings.push(("secondary-q", Box::new(Quit), true));
    if platform::IS_MAC {
        bindings.push(("cmd-m", Box::new(Run(Command::Minimize)), true));
    }
    for (keys, action) in platform::mac::KEYS {
        bindings.push((keys, action(), true));
    }

    let mut loaded = Vec::new();
    for (keys, action, even_typing) in bindings {
        let context = if even_typing { &anywhere } else { &typing_free };
        // why: only `load` knows what `secondary` means on this system.
        let binding = KeyBinding::load(keys, action, Some(context.clone()), false, None, cx)?;
        loaded.push(binding);
    }
    cx.bind_keys(loaded);
    cx.on_action(|_: &Quit, cx| cx.quit());
    platform::mac::init(cx);
    Ok(())
}
