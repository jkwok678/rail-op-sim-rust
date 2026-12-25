//! The menu bar.

use gpui_kit::{App, Menu, MenuItem};
use rail_session::{documents::SCENARIOS, shortcuts::ShortcutId};

use crate::{
    commands::{Command, Quit, Run},
    platform,
    settings::{Settings, ThemeChoice, Toggle},
    shell::APP_NAME,
};

/// An entry of a menu.
#[derive(Clone, Copy)]
pub enum Item {
    Do(Command),
    Line,
}

use Item::{Do, Line};
use ShortcutId as Id;

const fn key(id: ShortcutId) -> Item {
    Do(Command::Key(id))
}

const fn toggle(toggle: Toggle) -> Item {
    Do(Command::Toggle(toggle))
}

pub const SESSION: &[Item] = &[
    key(Id::OperateRunPause),
    key(Id::OperateSlower),
    key(Id::OperateFaster),
    Line,
    key(Id::OperateLog),
    key(Id::OperateActionsDue),
    Do(Command::Summary),
    Do(Command::SaveLog),
    Line,
    Do(Command::Restart),
];

pub const ROUTES: &[Item] = &[
    key(Id::RoutePreferred),
    key(Id::RouteAuto),
    key(Id::RouteUnrestricted),
    key(Id::RouteCallOn),
    key(Id::RouteCancel),
    Line,
    key(Id::RouteAutoAll),
];

pub const VIEW: &[Item] = &[
    key(Id::ZoomIn),
    key(Id::ZoomOut),
    key(Id::FitToView),
    key(Id::GoHome),
    Line,
    toggle(Toggle::TrackInfo),
    toggle(Toggle::TrainInfo),
    toggle(Toggle::TrainTimetable),
    toggle(Toggle::LongServiceRefs),
    toggle(Toggle::SignalsOnRight),
    toggle(Toggle::WarningSound),
    Line,
    Do(Command::Theme(ThemeChoice::Light)),
    Do(Command::Theme(ThemeChoice::Dark)),
    Do(Command::Theme(ThemeChoice::System)),
    Line,
    key(Id::Help),
];

fn item(item: Item, settings: &Settings) -> MenuItem {
    match item {
        Line => MenuItem::separator(),
        Do(command) => {
            let checked = match command {
                Command::Toggle(toggle) => settings.is_on(toggle),
                Command::Theme(choice) => settings.theme == choice,
                Command::Key(_)
                | Command::Scenario(_)
                | Command::Home
                | Command::Restart
                | Command::SaveLog
                | Command::Summary
                | Command::Pan(_)
                | Command::CloseWindow
                | Command::Minimize
                | Command::ZoomWindow => false,
            };
            MenuItem::action(command.label(), Run(command)).checked(checked)
        }
    }
}

fn menu(name: &'static str, items: &[Item], settings: &Settings) -> Menu {
    Menu::new(name).items(items.iter().map(|&entry| item(entry, settings)))
}

fn file_menu(settings: &Settings) -> Menu {
    let scenarios = (0..SCENARIOS.len())
        .map(|at| item(Do(Command::Scenario(at)), settings))
        .collect::<Vec<_>>();
    Menu::new("File").items([
        item(Do(Command::Home), settings),
        MenuItem::separator(),
        item(key(Id::Load), settings),
        MenuItem::submenu(Menu::new("Open Scenario").items(scenarios)),
        item(key(Id::Save), settings),
        MenuItem::separator(),
        item(Do(Command::CloseWindow), settings),
    ])
}

/// The whole bar, with the switches as they are now set.
pub fn menu_bar(settings: &Settings) -> Vec<Menu> {
    let mut app = platform::mac::app_items();
    app.push(MenuItem::action(format!("Quit {APP_NAME}"), Quit));
    vec![
        Menu::new(APP_NAME).items(app),
        file_menu(settings),
        menu("Session", SESSION, settings),
        menu("Routes", ROUTES, settings),
        menu("View", VIEW, settings),
        menu(
            "Window",
            &[Do(Command::Minimize), Do(Command::ZoomWindow)],
            settings,
        ),
    ]
}

pub fn set(settings: &Settings, cx: &mut App) {
    cx.set_menus(menu_bar(settings));
}
