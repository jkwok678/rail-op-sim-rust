//! The menu bar.

use gpui_kit::{App, Menu, MenuItem};
use rail_editor::tools::Tool;
use rail_session::{
    documents::{DocumentFileFormat, SCENARIOS},
    saves::AppMode,
    shortcuts::ShortcutId,
    tutorials::LessonId,
};

use crate::{
    commands::{Command, Quit, Run},
    map_image::{self, ImageKind},
    platform,
    settings::{Settings, ThemeChoice, Toggle},
    shell::{APP_NAME, TimetableExport},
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
    key(Id::SetHome),
    Line,
    toggle(Toggle::Grid),
    key(Id::ToggleLinkHighlights),
    toggle(Toggle::Directions),
    toggle(Toggle::HeatmapRedHigh),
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
    Do(Command::SaveFormat(DocumentFileFormat::Json)),
    Do(Command::SaveFormat(DocumentFileFormat::Yaml)),
    Line,
    key(Id::Help),
];

pub const TOOLS: &[Item] = &[
    Do(Command::Tool(Tool::Select)),
    Do(Command::Tool(Tool::Add)),
    Do(Command::Tool(Tool::Text)),
    Do(Command::Tool(Tool::Link)),
    Do(Command::Tool(Tool::Section)),
    Do(Command::Tool(Tool::Direction)),
    Line,
    key(Id::ToggleEraseMode),
    Line,
    key(Id::ModeRailway),
    key(Id::ModeTimetable),
    key(Id::ModeOperate),
];

pub const TIMETABLE: &[Item] = &[
    key(Id::PrevService),
    key(Id::NextService),
    key(Id::NextIssue),
    Line,
    key(Id::MoveActionUp),
    key(Id::MoveActionDown),
    key(Id::MoveServiceUp),
    key(Id::MoveServiceDown),
];

/// What the menu bar shows that can change.
#[derive(Clone, Copy, Default)]
pub struct MenuState<'a> {
    pub mode: AppMode,
    pub settings: Settings,
    /// The names of the steps that undo and redo would take.
    pub undo: Option<&'a str>,
    pub redo: Option<&'a str>,
    /// Whether there is a session to take a picture of.
    pub operating: bool,
}

fn item(item: Item, settings: &Settings) -> MenuItem {
    match item {
        Line => MenuItem::separator(),
        Do(command) => {
            let checked = match command {
                Command::Toggle(toggle) => settings.is_on(toggle),
                Command::Theme(choice) => settings.theme == choice,
                Command::SaveFormat(format) => settings.save_format == format,
                Command::Key(_)
                | Command::Tool(_)
                | Command::NewRailway
                | Command::SaveRailwayAs
                | Command::SaveTimetableAs
                | Command::ClearTimetable
                | Command::Export(_)
                | Command::SaveImage(_)
                | Command::ImportRailos
                | Command::ExportRailos
                | Command::Tutorial(_)
                | Command::CheckUpdates
                | Command::Saves
                | Command::Scenario(_)
                | Command::Home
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

fn file_menu(state: &MenuState<'_>) -> Menu {
    let settings = &state.settings;
    let images = ImageKind::ALL
        .into_iter()
        .filter(|&kind| state.operating || kind != ImageKind::Operating)
        .map(|kind| item(Do(Command::SaveImage(kind)), settings))
        .collect::<Vec<_>>();
    let scenarios = (0..SCENARIOS.len())
        .map(|at| item(Do(Command::Scenario(at)), settings))
        .collect::<Vec<_>>();
    let writing = state.mode == AppMode::Timetable;
    let mut items = vec![
        item(Do(Command::Home), settings),
        MenuItem::separator(),
        item(Do(Command::NewRailway), settings),
    ];
    if writing {
        items.push(item(Do(Command::ClearTimetable), settings));
    }
    items.extend([
        item(key(Id::Load), settings),
        item(Do(Command::ImportRailos), settings),
        MenuItem::submenu(Menu::new("Open Scenario").items(scenarios)),
        MenuItem::separator(),
    ]);
    if writing {
        items.extend([
            MenuItem::action("Save Timetable", Run(Command::Key(Id::Save))),
            item(Do(Command::SaveTimetableAs), settings),
            item(Do(Command::Export(TimetableExport::TextList)), settings),
            item(Do(Command::Export(TimetableExport::Spreadsheet)), settings),
            item(Do(Command::ExportRailos), settings),
        ]);
    } else {
        items.extend([
            item(key(Id::Save), settings),
            item(Do(Command::SaveRailwayAs), settings),
        ]);
    }
    items.extend([
        item(Do(Command::Saves), settings),
        MenuItem::submenu(Menu::new(map_image::LABEL).items(images)),
        MenuItem::separator(),
        item(Do(Command::CloseWindow), settings),
    ]);
    Menu::new("File").items(items)
}

/// Undo and redo say which step they would take.
fn edit_menu(state: &MenuState<'_>) -> Menu {
    let step = |id: ShortcutId, step: Option<&str>| {
        let command = Command::Key(id);
        let name = match step {
            Some(step) => format!("{} {step}", command.label()),
            None => command.label().to_owned(),
        };
        MenuItem::action(name, Run(command))
    };
    let settings = &state.settings;
    Menu::new("Edit").items([
        step(Id::Undo, state.undo),
        step(Id::Redo, state.redo),
        MenuItem::separator(),
        item(key(Id::Cut), settings),
        item(key(Id::Copy), settings),
        item(key(Id::Paste), settings),
        item(key(Id::DeleteElement), settings),
    ])
}

fn help_menu(settings: &Settings) -> Menu {
    let tutorials = LessonId::ALL
        .into_iter()
        .map(|lesson| item(Do(Command::Tutorial(lesson)), settings))
        .collect::<Vec<_>>();
    Menu::new("Help").items([
        MenuItem::submenu(Menu::new("Tutorials").items(tutorials)),
        MenuItem::separator(),
        item(key(Id::Help), settings),
        MenuItem::separator(),
        item(Do(Command::CheckUpdates), settings),
    ])
}

/// The whole bar, with the switches as they are now set.
pub fn menu_bar(state: &MenuState<'_>) -> Vec<Menu> {
    let settings = &state.settings;
    let mut app = platform::mac::app_items();
    app.push(MenuItem::action(format!("Quit {APP_NAME}"), Quit));
    vec![
        Menu::new(APP_NAME).items(app),
        file_menu(state),
        edit_menu(state),
        menu("Tools", TOOLS, settings),
        menu("Timetable", TIMETABLE, settings),
        menu("Session", SESSION, settings),
        menu("Routes", ROUTES, settings),
        menu("View", VIEW, settings),
        menu(
            "Window",
            &[Do(Command::Minimize), Do(Command::ZoomWindow)],
            settings,
        ),
        help_menu(settings),
    ]
}

pub fn set(state: &MenuState<'_>, cx: &mut App) {
    cx.set_menus(menu_bar(state));
}
