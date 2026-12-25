//! What differs from one system to another.

use std::path::PathBuf;

pub mod sound;
pub mod updates;

/// Where the settings are kept, or `None` when the system has no such place.
pub fn settings_file() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("rail-op-sim")
            .join("settings.json"),
    )
}

pub const IS_MAC: bool = cfg!(target_os = "macos");

/// The items only a Mac's application menu has.
#[cfg(target_os = "macos")]
pub mod mac {
    use gpui_kit::{App, MenuItem, SystemMenuType, actions};

    actions!(rail_mac, [Hide, HideOthers, ShowAll]);

    pub fn init(cx: &mut App) {
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    }

    pub fn app_items() -> Vec<MenuItem> {
        vec![
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide rail-op-sim", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
        ]
    }

    /// A key and what it does.
    pub type Key = (&'static str, fn() -> Box<dyn gpui_kit::Action>);

    pub const KEYS: [Key; 2] = [
        ("cmd-h", || Box::new(Hide)),
        ("alt-cmd-h", || Box::new(HideOthers)),
    ];
}

#[cfg(not(target_os = "macos"))]
pub mod mac {
    use gpui_kit::{Action, App, MenuItem};

    pub fn init(_: &mut App) {}

    pub fn app_items() -> Vec<MenuItem> {
        Vec::new()
    }

    pub type Key = (&'static str, fn() -> Box<dyn Action>);

    pub const KEYS: [Key; 0] = [];
}
