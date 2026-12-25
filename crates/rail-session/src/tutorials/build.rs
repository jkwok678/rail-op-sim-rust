//! The "Build a railway" tutorial.
//!
//! why: as in the first tutorial, the step is worked out from the railway each
//! time and never counted, so undo, mistakes and working ahead are all safe.

use rail_core::map::connectivity::ConnectivityReport;
use rail_core::timetable::Cell;
use rail_core::track::{DEFAULT_MAIN_SPEED, TrackKind};

use super::LessonCard;
use super::operate::key;
use super::practice_line::{
    FaultKind, PracticeLine, STATION_SQUARES, platforms_of, runs_east, station_name,
};
use crate::shortcuts::ShortcutId;

/// why: the outer two straights keep the platforms clear of the signals.
const STATION_LENGTH: usize = 4;

pub const BUILD_STEPS: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildTool {
    Select,
    Add,
    Text,
    Link,
    Section,
    Direction,
}

#[derive(Debug, Clone, Copy)]
pub struct BuildEditorSnapshot<'a> {
    pub tool: BuildTool,
    pub selected_kind: Option<&'a str>,
    pub selected_subtype: Option<&'a str>,
    pub section_start: bool,
    pub section_has_tracks: bool,
    pub direction_start: bool,
    pub direction_erase: bool,
    pub total_tracks: usize,
    pub connectivity: Option<&'a ConnectivityReport>,
    /// The first problem cell on the map, if any (from `documents::problem_cells`).
    pub first_issue: Option<Cell>,
}

#[derive(Debug, Clone, Copy)]
pub struct BuildSession<'a> {
    pub intro_read: bool,
    pub line: &'a PracticeLine,
    pub editor: &'a BuildEditorSnapshot<'a>,
}

struct Piece {
    kind: &'static str,
    /// why: the palette's own words, so that the user finds the button.
    button: &'static str,
    subtype: &'static str,
    tile: &'static str,
}

/// why: the palette names its tiles by code, so the text gives the code and says what it looks like.
const WEST_EXIT: Piece = Piece {
    kind: "exit",
    button: "Exit",
    subtype: "EXITLEFT",
    tile: "the one with its dots on the left",
};
const EAST_EXIT: Piece = Piece {
    kind: "exit",
    button: "Exit",
    subtype: "EXITRIGHT",
    tile: "the one with its dots on the right",
};
const STRAIGHT: Piece = Piece {
    kind: "straight",
    button: "Straight",
    subtype: "STRAIGHTH",
    tile: "the level one",
};
const SIGNAL: Piece = Piece {
    kind: "signal",
    button: "Signal",
    subtype: "SIGNALRIGHT",
    tile: "the level one with its light above the track",
};
const PLATFORM: Piece = Piece {
    kind: "platform",
    button: "Platform",
    subtype: "PLATFORM_UP_SET",
    tile: "the one above the track",
};

const NEXT_SQUARE: &str = "the next square to the right";

/// why: says only what is left to press, so that the text moves on with the user.
fn place(
    editor: &BuildEditorSnapshot<'_>,
    piece: &Piece,
    where_text: &str,
    is_mac: bool,
) -> String {
    let open = editor.tool == BuildTool::Add;
    if open && editor.selected_kind == Some(piece.kind) {
        return if editor.selected_subtype == Some(piece.subtype) {
            format!("Click {where_text}.")
        } else {
            format!(
                "Choose {}, {}. Then click {where_text}.",
                piece.subtype, piece.tile
            )
        };
    }
    let start = if !open {
        format!(
            "Choose Add ({}) in the toolbar, then {}",
            key(ShortcutId::ToolAdd, is_mac),
            piece.button
        )
    } else if editor.selected_kind.is_some() {
        format!(
            "Press the back arrow in the Add panel, then choose {}",
            piece.button
        )
    } else {
        format!("In the Add panel, choose {}", piece.button)
    };
    format!(
        "{start} and {}, {}. Then click {where_text}.",
        piece.subtype, piece.tile
    )
}

fn fault_text(fault: FaultKind) -> &'static str {
    match fault {
        FaultKind::Unjoined => "does not join the line",
        FaultKind::WrongWaySignal => {
            "is a signal facing the wrong way, and trains going right would run past it"
        }
        FaultKind::ExtraSignal => "is a third signal, and this line only needs two",
        FaultKind::ShortStation => "is a signal, but the station needs more track before it",
        FaultKind::EarlyExit => "is an exit, but the line is not finished",
        FaultKind::OtherPiece => "is not a piece this line needs",
    }
}

fn remove_hint(editor: &BuildEditorSnapshot<'_>, is_mac: bool) -> String {
    if editor.tool == BuildTool::Add {
        "Right-click it to take it away.".to_owned()
    } else {
        format!(
            "Choose Add ({}), then right-click it to take it away.",
            key(ShortcutId::ToolAdd, is_mac)
        )
    }
}

fn west_end_text(session: &BuildSession<'_>, is_mac: bool) -> String {
    match session.line.pieces.len() {
        0 => format!(
            "Trains come in here. {}",
            place(
                session.editor,
                &WEST_EXIT,
                "an empty square on the left of the map",
                is_mac
            )
        ),
        1 => format!(
            "Next, one piece of straight track. {}",
            place(session.editor, &STRAIGHT, NEXT_SQUARE, is_mac)
        ),
        _ => format!(
            "Now a signal, to hold trains outside the station. {}",
            place(session.editor, &SIGNAL, NEXT_SQUARE, is_mac)
        ),
    }
}

fn station_text(session: &BuildSession<'_>, is_mac: bool) -> String {
    let left = STATION_LENGTH.saturating_sub(session.line.station.len());
    let pieces = if left == 1 {
        "one more straight".to_owned()
    } else {
        format!("{left} more straights")
    };
    format!(
        "The station needs {pieces}. {}",
        place(session.editor, &STRAIGHT, NEXT_SQUARE, is_mac)
    )
}

fn east_end_text(session: &BuildSession<'_>, is_mac: bool) -> String {
    if session.line.signals.len() < 2 {
        return format!(
            "A second signal holds trains at the station until the way out is clear. {}",
            place(session.editor, &SIGNAL, NEXT_SQUARE, is_mac)
        );
    }
    if session
        .line
        .pieces
        .last()
        .is_some_and(|piece| piece.kind == TrackKind::Signal)
    {
        format!(
            "One more straight. {}",
            place(session.editor, &STRAIGHT, NEXT_SQUARE, is_mac)
        )
    } else {
        format!(
            "Trains leave here. {}",
            place(session.editor, &EAST_EXIT, NEXT_SQUARE, is_mac)
        )
    }
}

fn platform_text(session: &BuildSession<'_>, is_mac: bool) -> String {
    if platforms_of(session.line).is_empty() {
        format!(
            "Trains can only call where there is a platform. {}",
            place(
                session.editor,
                &PLATFORM,
                "one of the middle two straights between the signals",
                is_mac
            )
        )
    } else {
        format!(
            "A train is two squares long, so it needs one more. {}",
            place(
                session.editor,
                &PLATFORM,
                "the straight beside the first platform",
                is_mac
            )
        )
    }
}

fn name_text(editor: &BuildEditorSnapshot<'_>, is_mac: bool) -> String {
    if editor.tool == BuildTool::Text {
        "Click a platform and type a name, such as Elmfield. Platforms side by side share it."
            .to_owned()
    } else {
        format!(
            "A timetable needs a name to call at. Choose Add text ({}), then click a platform.",
            key(ShortcutId::ToolText, is_mac)
        )
    }
}

fn speed_text(editor: &BuildEditorSnapshot<'_>, is_mac: bool) -> String {
    if editor.tool != BuildTool::Section {
        return format!(
            "Track starts at {DEFAULT_MAIN_SPEED} km/h. To set a limit, choose Set speed & length ({}), then click the exit at each end.",
            key(ShortcutId::ToolSection, is_mac)
        );
    }
    if editor.section_has_tracks {
        return "Type a lower speed in the panel, such as 100, and press Apply.".to_owned();
    }
    if editor.section_start {
        "Now click the piece where the limit ends, such as the other exit.".to_owned()
    } else {
        "Click the piece where the limit starts, such as the exit on the left.".to_owned()
    }
}

fn something_else(editor: &BuildEditorSnapshot<'_>, is_mac: bool) -> String {
    let where_text = editor
        .first_issue
        .map_or_else(String::new, |at| format!(" at ({}, {})", at.gx, at.gy));
    format!(
        "Your line is right, but something else on the map{where_text} is not finished. The status bar says what. If you do not need it: {}",
        remove_hint(editor, is_mac)
    )
}

fn direction_text(session: &BuildSession<'_>, is_mac: bool) -> String {
    let editor = session.editor;
    let ready_for_directions = editor
        .connectivity
        .is_some_and(|c| c.connected && c.unnamed.is_empty());
    if !ready_for_directions || runs_east(session.line) {
        return something_else(editor, is_mac);
    }
    if editor.tool != BuildTool::Direction {
        return format!(
            "Last, say which way trains run. Choose Set direction ({}), then click the exit on the left and the exit on the right.",
            key(ShortcutId::ToolDirection, is_mac)
        );
    }
    if editor.direction_erase {
        return format!(
            "Turn off Erase directions ({}) first.",
            key(ShortcutId::ToggleEraseMode, is_mac)
        );
    }
    if editor.direction_start {
        "Now click the exit on the right.".to_owned()
    } else {
        "Click the exit on the left first. The arrows run from the first click to the second."
            .to_owned()
    }
}

fn speed_limit_set(line: &PracticeLine) -> bool {
    line.pieces
        .iter()
        .any(|piece| piece.main_speed != DEFAULT_MAIN_SPEED)
}

pub fn build_card(session: &BuildSession<'_>, is_mac: bool) -> LessonCard {
    let line = session.line;
    let editor = session.editor;
    let complete = editor.connectivity.is_some_and(|c| c.complete);
    let (step, title, step_text) = if !session.intro_read {
        (
            1,
            "Welcome",
            "You will build a line with one station, for trains running from left to right. Each click places one piece. If you slip, right-click a piece to take it away, or use Undo.".to_owned(),
        )
    } else if line.signals.is_empty() {
        (2, "The way in", west_end_text(session, is_mac))
    } else if line.station.len() < STATION_LENGTH && line.signals.len() <= 1 {
        (3, "The station track", station_text(session, is_mac))
    } else if line.east_exit.is_none() {
        (4, "The way out", east_end_text(session, is_mac))
    } else if platforms_of(line).len() < STATION_SQUARES {
        (5, "Add two platforms", platform_text(session, is_mac))
    } else if station_name(line).is_none() {
        (6, "Name the station", name_text(editor, is_mac))
    } else if !speed_limit_set(line) {
        (7, "Set a speed limit", speed_text(editor, is_mac))
    } else if !(runs_east(line) && complete) {
        (8, "Set the direction", direction_text(session, is_mac))
    } else {
        let name = station_name(line).unwrap_or("");
        (
            9,
            "That's it",
            format!(
                "Your railway is complete, and trains can call at {name}. Next it needs a timetable to say when they run."
            ),
        )
    };
    let text = match line.fault {
        Some(fault) if session.intro_read => format!(
            "Piece {} from the left {}. {}",
            line.pieces.len() + 1,
            fault_text(fault),
            remove_hint(editor, is_mac)
        ),
        _ => step_text,
    };
    LessonCard {
        step,
        title,
        text,
        stuck: false,
        can_next: step == 1,
        can_restart: editor.total_tracks > 0,
    }
}
