//! Everything the window can be told to do: its name, its key and when it works.
//! The key bindings, the tooltips and the menu bar are all made from this.

use std::rc::Rc;

use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate, Result, actions};
use rail_editor::tools::Tool;
use rail_session::{
    documents::{DocumentFileFormat, SCENARIOS},
    saves::AppMode,
    shortcuts::{ShortcutId, ShortcutState, is_live},
    tutorials::LessonId,
};

use crate::{
    map_image::ImageKind,
    platform,
    settings::{ThemeChoice, Toggle},
    shell::TimetableExport,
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
    /// Takes up a tool of the railway editor.
    Tool(Tool),
    NewRailway,
    /// Writes the railway to a file picked each time.
    SaveRailwayAs,
    /// Writes the timetable to a file picked each time.
    SaveTimetableAs,
    /// Removes every service and comment, after asking.
    ClearTimetable,
    Export(TimetableExport),
    /// Writes a picture of the whole railway to a PNG file.
    SaveImage(ImageKind),
    /// Opens the RailOS `.rly` / `.ttb` import dialog.
    ImportRailos,
    /// Exports the open timetable as a RailOS `.ttb` file.
    ExportRailos,
    /// Chooses the default format for newly created files.
    SaveFormat(DocumentFileFormat),
    /// Starts one of the interactive tutorials.
    Tutorial(LessonId),
    /// Checks GitHub Releases for a newer version.
    CheckUpdates,
    /// The dialog of saves.
    Saves,
    /// The default timetable of a scenario, by its place in [`SCENARIOS`].
    Scenario(usize),
    /// The welcome screen.
    Home,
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

/// The registry's entry for a tool.
fn tool_shortcut(tool: Tool) -> ShortcutId {
    match tool {
        Tool::Select => ShortcutId::ToolSelect,
        Tool::Add => ShortcutId::ToolAdd,
        Tool::Text => ShortcutId::ToolText,
        Tool::Link => ShortcutId::ToolLink,
        Tool::Section => ShortcutId::ToolSection,
        Tool::Direction => ShortcutId::ToolDirection,
    }
}

impl Command {
    /// The registry's entry for this, which holds its key.
    pub fn shortcut(self) -> Option<ShortcutId> {
        match self {
            Self::Key(id) => Some(id),
            Self::Tool(tool) => Some(tool_shortcut(tool)),
            Self::Toggle(toggle) => match toggle {
                Toggle::TrackInfo => Some(ShortcutId::ToggleTrackInfo),
                Toggle::TrainInfo => Some(ShortcutId::ToggleTrainInfo),
                Toggle::TrainTimetable => Some(ShortcutId::ToggleTrainTimetable),
                Toggle::Grid => Some(ShortcutId::ToggleGrid),
                Toggle::Directions => Some(ShortcutId::ToggleDirections),
                Toggle::LongServiceRefs
                | Toggle::SignalsOnRight
                | Toggle::WarningSound
                | Toggle::FlashWarnings
                | Toggle::HeatmapRedHigh => None,
            },
            Self::Theme(_)
            | Self::NewRailway
            | Self::SaveRailwayAs
            | Self::SaveTimetableAs
            | Self::ClearTimetable
            | Self::Export(_)
            | Self::SaveImage(_)
            | Self::ImportRailos
            | Self::ExportRailos
            | Self::SaveFormat(_)
            | Self::Tutorial(_)
            | Self::CheckUpdates
            | Self::Saves
            | Self::Scenario(_)
            | Self::Home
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
            Self::Key(ShortcutId::Save) => "Save Railway",
            Self::Key(id) => id.shortcut().label,
            Self::Toggle(toggle) => toggle.label(),
            Self::Theme(choice) => choice.label(),
            Self::Tool(tool) => tool.label(),
            Self::NewRailway => "New Railway",
            Self::SaveRailwayAs => "Save Railway As\u{2026}",
            Self::SaveTimetableAs => "Save Timetable As\u{2026}",
            Self::ClearTimetable => "Clear Timetable",
            Self::Export(TimetableExport::TextList) => "Export as a text list (.txt)",
            Self::Export(TimetableExport::Spreadsheet) => "Export as a spreadsheet (.csv)",
            Self::SaveImage(kind) => kind.label(),
            Self::ImportRailos => "Import from RailOS\u{2026}",
            Self::ExportRailos => "Export for RailOS (.ttb)",
            Self::SaveFormat(DocumentFileFormat::Json) => "Save format: JSON",
            Self::SaveFormat(DocumentFileFormat::Yaml) => "Save format: YAML",
            Self::Tutorial(lesson) => lesson.title(),
            Self::CheckUpdates => "Check for Updates\u{2026}",
            Self::Saves => "Saves\u{2026}",
            Self::Scenario(at) => SCENARIOS
                .get(at)
                .map_or("Scenario", |scenario| scenario.name),
            Self::Home => "Home",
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
                Self::SaveLog | Self::Summary => is_live(ShortcutId::OperateLog, state),
                // why: these replace the documents, which no dialog may have done behind it.
                Self::Scenario(_)
                | Self::Home
                | Self::NewRailway
                | Self::Saves
                | Self::Tutorial(_) => is_live(ShortcutId::Help, state),
                Self::ImportRailos => {
                    state.mode != AppMode::Operate && is_live(ShortcutId::Help, state)
                }
                Self::ExportRailos => {
                    state.mode == AppMode::Timetable && is_live(ShortcutId::Help, state)
                }
                Self::SaveRailwayAs => {
                    state.mode == AppMode::Railway && is_live(ShortcutId::Help, state)
                }
                Self::SaveTimetableAs | Self::ClearTimetable | Self::Export(_) => {
                    state.mode == AppMode::Timetable && is_live(ShortcutId::Help, state)
                }
                Self::SaveImage(kind) => {
                    (kind != ImageKind::Operating || state.mode == AppMode::Operate)
                        && is_live(ShortcutId::Help, state)
                }
                Self::Pan(_) => is_live(ShortcutId::ZoomIn, state),
                Self::Key(_)
                | Self::Tool(_)
                | Self::Toggle(_)
                | Self::Theme(_)
                | Self::SaveFormat(_)
                | Self::CheckUpdates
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
    let tools = Tool::ALL.into_iter().map(Command::Tool);
    let keyed = ShortcutId::ALL.into_iter().map(Command::Key);
    for command in keyed.chain(toggles).chain(tools) {
        let Some(id) = command.shortcut() else {
            continue;
        };
        // why: a key with a switch or a tool is bound once, as that and not as the bare key.
        let bare = matches!(command, Command::Key(_));
        let taken = Toggle::ALL
            .into_iter()
            .any(|toggle| Command::Toggle(toggle).shortcut() == Some(id))
            || Tool::ALL.into_iter().any(|tool| tool_shortcut(tool) == id);
        if bare && taken {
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
