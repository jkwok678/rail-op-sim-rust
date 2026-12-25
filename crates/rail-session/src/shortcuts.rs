//! Every key, what it is called and when it works.
//!
//! why: nothing outside this file contains a key string, so a key cannot drift from what the interface says.

use crate::saves::AppMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutId {
    ToolSelect,
    ToolAdd,
    ToolText,
    ToolLink,
    ToolSection,
    ToolDirection,
    ToggleEraseMode,
    ToggleGrid,
    ToggleLinkHighlights,
    ToggleDirections,
    ToggleTrackInfo,
    ToggleTrainInfo,
    ToggleTrainTimetable,
    ModeRailway,
    ModeTimetable,
    ModeOperate,
    OperateRunPause,
    OperateSlower,
    OperateFaster,
    RouteAuto,
    RouteAutoAll,
    RoutePreferred,
    RouteUnrestricted,
    RouteCallOn,
    RouteCancel,
    OperateLog,
    OperateActionsDue,
    PrevService,
    NextService,
    NextIssue,
    MoveActionUp,
    MoveActionDown,
    MoveServiceUp,
    MoveServiceDown,
    ZoomIn,
    ZoomOut,
    FitToView,
    GoHome,
    SetHome,
    Save,
    Load,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    DeleteElement,
    DeleteElementBackspace,
    Escape,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutGroup {
    Mode,
    Operate,
    Timetable,
    Tools,
    Edit,
    View,
    Display,
    File,
    Help,
}

impl ShortcutGroup {
    /// why: the order the reference overlay shows its headings.
    pub const ALL: [Self; 9] = [
        Self::Mode,
        Self::Operate,
        Self::Timetable,
        Self::Tools,
        Self::Edit,
        Self::View,
        Self::Display,
        Self::File,
        Self::Help,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Mode => "Mode",
            Self::Operate => "Operate",
            Self::Timetable => "Timetable",
            Self::Tools => "Tools",
            Self::Edit => "Edit",
            Self::View => "View",
            Self::Display => "Display",
            Self::File => "File",
            Self::Help => "Help",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub id: ShortcutId,
    /// The key as GPUI binds it.
    pub key: &'static str,
    /// One badge per key, on a Mac and elsewhere.
    mac: &'static [&'static str],
    other: &'static [&'static str],
    pub label: &'static str,
    pub group: ShortcutGroup,
}

impl Shortcut {
    pub fn keys(&self, mac: bool) -> &'static [&'static str] {
        if mac { self.mac } else { self.other }
    }

    pub fn display(&self, mac: bool) -> String {
        self.keys(mac).join(if mac { " " } else { "+" })
    }
}

const fn plain(
    id: ShortcutId,
    key: &'static str,
    badge: &'static [&'static str],
    label: &'static str,
    group: ShortcutGroup,
) -> Shortcut {
    modified(id, key, badge, badge, label, group)
}

const fn modified(
    id: ShortcutId,
    key: &'static str,
    mac: &'static [&'static str],
    other: &'static [&'static str],
    label: &'static str,
    group: ShortcutGroup,
) -> Shortcut {
    Shortcut {
        id,
        key,
        mac,
        other,
        label,
        group,
    }
}

impl ShortcutId {
    pub const ALL: [Self; 50] = [
        Self::ToolSelect,
        Self::ToolAdd,
        Self::ToolText,
        Self::ToolLink,
        Self::ToolSection,
        Self::ToolDirection,
        Self::ToggleEraseMode,
        Self::ToggleGrid,
        Self::ToggleLinkHighlights,
        Self::ToggleDirections,
        Self::ToggleTrackInfo,
        Self::ToggleTrainInfo,
        Self::ToggleTrainTimetable,
        Self::ModeRailway,
        Self::ModeTimetable,
        Self::ModeOperate,
        Self::OperateRunPause,
        Self::OperateSlower,
        Self::OperateFaster,
        Self::RouteAuto,
        Self::RouteAutoAll,
        Self::RoutePreferred,
        Self::RouteUnrestricted,
        Self::RouteCallOn,
        Self::RouteCancel,
        Self::OperateLog,
        Self::OperateActionsDue,
        Self::PrevService,
        Self::NextService,
        Self::NextIssue,
        Self::MoveActionUp,
        Self::MoveActionDown,
        Self::MoveServiceUp,
        Self::MoveServiceDown,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::FitToView,
        Self::GoHome,
        Self::SetHome,
        Self::Save,
        Self::Load,
        Self::Undo,
        Self::Redo,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::DeleteElement,
        Self::DeleteElementBackspace,
        Self::Escape,
        Self::Help,
    ];

    pub fn shortcut(self) -> Shortcut {
        use ShortcutGroup::{Display, Edit, File, Help, Mode, Operate, Timetable, Tools, View};
        let id = self;
        match self {
            // why: digits follow the toolbar top to bottom, so 1-6 reads in the same order.
            Self::ToolSelect => plain(id, "1", &["1"], "Select", Tools),
            // why: the same palette also places platforms, concourses, parapets, names and crossings.
            Self::ToolAdd => plain(id, "2", &["2"], "Add track or element", Tools),
            Self::ToolText => plain(id, "3", &["3"], "Add text", Tools),
            Self::ToolLink => plain(id, "4", &["4"], "Link", Tools),
            Self::ToolSection => plain(id, "5", &["5"], "Set speed & length", Tools),
            Self::ToolDirection => plain(id, "6", &["6"], "Set direction", Tools),
            Self::ToggleEraseMode => {
                plain(id, "e", &["E"], "Erase directions (direction tool)", Tools)
            }
            // why: mnemonic letters, because the tools already took the digits.
            Self::ToggleGrid => plain(id, "g", &["G"], "Show grid", Display),
            Self::ToggleLinkHighlights => plain(id, "l", &["L"], "Show link highlights", Display),
            Self::ToggleDirections => plain(id, "d", &["D"], "Show direction arrows", Display),
            Self::ToggleTrackInfo => plain(id, "i", &["I"], "Show track info", Display),
            Self::ToggleTrainInfo => plain(id, "h", &["H"], "Show train info", Display),
            Self::ToggleTrainTimetable => plain(id, "b", &["B"], "Show train timetable", Display),
            // why: one key per mode, so a key always lands in the same place. Letters, because the tools own the digits.
            Self::ModeRailway => plain(id, "r", &["R"], "Railway mode", Mode),
            Self::ModeTimetable => plain(id, "t", &["T"], "Timetable mode", Mode),
            Self::ModeOperate => plain(id, "o", &["O"], "Operate mode", Mode),
            // why: route kinds use their initials. The railway tools own the digits RailOS used for them.
            Self::OperateRunPause => plain(id, "p", &["P"], "Run / pause the clock", Operate),
            Self::OperateSlower => plain(id, ",", &[","], "Slow the clock down", Operate),
            Self::OperateFaster => plain(id, ".", &["."], "Speed the clock up", Operate),
            Self::RouteAuto => plain(id, "a", &["A"], "Automatic signals route", Operate),
            Self::RouteAutoAll => modified(
                id,
                "shift-a",
                &["⇧", "A"],
                &["Shift", "A"],
                "Set every automatic signals route",
                Operate,
            ),
            Self::RoutePreferred => plain(id, "s", &["S"], "Preferred route", Operate),
            Self::RouteUnrestricted => plain(id, "u", &["U"], "Unrestricted route", Operate),
            Self::RouteCallOn => modified(
                id,
                "shift-o",
                &["⇧", "O"],
                &["Shift", "O"],
                "Calling-on signal",
                Operate,
            ),
            Self::RouteCancel => plain(
                id,
                "c",
                &["C"],
                "Cancel or cut routes (right-click one)",
                Operate,
            ),
            Self::OperateLog => plain(id, "j", &["J"], "Show performance log", Operate),
            Self::OperateActionsDue => plain(id, "k", &["K"], "Show actions due", Operate),
            // why: Alt+arrows reorder, leaving the plain arrows for panning the map.
            Self::PrevService => plain(id, "[", &["["], "Previous service", Timetable),
            Self::NextService => plain(id, "]", &["]"], "Next service", Timetable),
            Self::NextIssue => plain(id, "n", &["N"], "Next problem", Timetable),
            Self::MoveActionUp => modified(
                id,
                "alt-up",
                &["\u{2325}", "\u{2191}"],
                &["Alt", "\u{2191}"],
                "Move action up",
                Timetable,
            ),
            Self::MoveActionDown => modified(
                id,
                "alt-down",
                &["\u{2325}", "\u{2193}"],
                &["Alt", "\u{2193}"],
                "Move action down",
                Timetable,
            ),
            Self::MoveServiceUp => modified(
                id,
                "alt-shift-up",
                &["\u{2325}", "\u{21e7}", "\u{2191}"],
                &["Alt", "Shift", "\u{2191}"],
                "Move service up",
                Timetable,
            ),
            Self::MoveServiceDown => modified(
                id,
                "alt-shift-down",
                &["\u{2325}", "\u{21e7}", "\u{2193}"],
                &["Alt", "Shift", "\u{2193}"],
                "Move service down",
                Timetable,
            ),
            Self::ZoomIn => plain(id, "=", &["="], "Zoom in", View),
            Self::ZoomOut => plain(id, "-", &["-"], "Zoom out", View),
            Self::FitToView => plain(id, "f", &["F"], "Fit to view", View),
            Self::GoHome => plain(id, "home", &["Home"], "Go to the home view", View),
            Self::SetHome => modified(
                id,
                "shift-h",
                &["⇧", "H"],
                &["Shift", "H"],
                "Set the home view",
                View,
            ),
            Self::Save => modified(id, "secondary-s", &["⌘", "S"], &["Ctrl", "S"], "Save", File),
            Self::Load => modified(id, "secondary-o", &["⌘", "O"], &["Ctrl", "O"], "Load", File),
            Self::Undo => modified(id, "secondary-z", &["⌘", "Z"], &["Ctrl", "Z"], "Undo", Edit),
            Self::Redo => modified(
                id,
                "secondary-shift-z",
                &["⌘", "⇧", "Z"],
                &["Ctrl", "Shift", "Z"],
                "Redo",
                Edit,
            ),
            Self::Cut => modified(id, "secondary-x", &["⌘", "X"], &["Ctrl", "X"], "Cut", Edit),
            Self::Copy => modified(id, "secondary-c", &["⌘", "C"], &["Ctrl", "C"], "Copy", Edit),
            Self::Paste => modified(
                id,
                "secondary-v",
                &["⌘", "V"],
                &["Ctrl", "V"],
                "Paste",
                Edit,
            ),
            // why: a Mac laptop has only Backspace, under the name Delete, so both keys do it.
            Self::DeleteElement => plain(id, "delete", &["Delete"], "Delete selection", Edit),
            Self::DeleteElementBackspace => {
                plain(id, "backspace", &["Backspace"], "Delete selection", Edit)
            }
            Self::Escape => plain(id, "escape", &["Esc"], "Cancel / back out", Edit),
            Self::Help => plain(id, "?", &["?"], "Keyboard shortcuts", Help),
        }
    }
}

pub fn shortcuts_in_group(group: ShortcutGroup) -> impl Iterator<Item = Shortcut> {
    ShortcutId::ALL
        .into_iter()
        .map(ShortcutId::shortcut)
        .filter(move |shortcut| shortcut.group == group)
}

pub const DIALOG_TITLE: &str = "Keyboard shortcuts";
pub const DIALOG_DESCRIPTION: &str = "Drag or use the arrow keys to pan; scroll to zoom.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortcutState {
    pub mode: AppMode,
    /// A railway and timetable are open for operating.
    pub session_open: bool,
    /// why: calling-on (§5.13) is offered only while some train can take it.
    pub can_call_on: bool,
    pub operate_dialog_open: bool,
    /// why: a dialog that is saving or replacing the documents is open, so no key may change or reload them behind it.
    pub documents_locked: bool,
    pub shortcuts_open: bool,
    /// The direction tool is in hand.
    pub direction_tool: bool,
    pub element_selected: bool,
    pub area_selected: bool,
    pub piece_held: bool,
    /// why: of the document the mode edits, the railway or the timetable.
    pub can_undo: bool,
    pub can_redo: bool,
    /// why: the direction tool stays dead until every link is joined and every portal paired.
    pub railway_connected: bool,
    /// A dialog of the railway editor is asking for text.
    pub edit_dialog_open: bool,
    pub timetable: TimetableKeys,
}

/// What the timetable editor's keys would have to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimetableKeys {
    pub can_step: bool,
    pub can_move_action_up: bool,
    pub can_move_action_down: bool,
    pub can_next_issue: bool,
    pub can_copy: bool,
    pub can_paste: bool,
    pub can_move_service_up: bool,
    pub can_move_service_down: bool,
    /// why: list keys stay out of a pick on the map, which Escape cancels.
    pub picking: bool,
}

/// why: mirrors the buttons' disabled states, so a key cannot do what its button refuses.
pub fn is_live(id: ShortcutId, state: &ShortcutState) -> bool {
    use ShortcutId as Id;
    // why: the shortcuts overlay has no input, so letters would reach the map behind it.
    let typing_dialog_open =
        state.edit_dialog_open || state.operate_dialog_open || state.documents_locked;
    let overlay_open = typing_dialog_open || state.shortcuts_open;
    // why: the map is read-only outside railway mode, so its keys die with the toolbar.
    let tools_live = !overlay_open && state.mode == AppMode::Railway;
    let editing = !overlay_open && state.mode != AppMode::Operate;
    let timetable = &state.timetable;
    let in_timetable = state.mode == AppMode::Timetable;
    let list_live = !overlay_open && in_timetable && !timetable.picking;
    // why: one set of keys for the map and the timetable, so the mode decides which of them must have something to act on.
    let clipboard = if in_timetable { list_live } else { tools_live };
    let can_copy = if in_timetable {
        timetable.can_copy
    } else {
        state.area_selected
    };
    let operate_live = !overlay_open && state.session_open;
    // why: while a piece is held, Delete could mean the piece or the area it came from.
    let can_delete =
        tools_live && !state.piece_held && (state.element_selected || state.area_selected);
    match id {
        Id::ToolSelect
        | Id::ToolAdd
        | Id::ToolText
        | Id::ToolLink
        | Id::ToolSection
        | Id::SetHome => tools_live,
        Id::Paste => clipboard && (!in_timetable || timetable.can_paste),
        Id::ToolDirection => tools_live && state.railway_connected,
        Id::ToggleEraseMode => tools_live && state.direction_tool,
        Id::Cut | Id::Copy => clipboard && can_copy,
        Id::DeleteElement | Id::DeleteElementBackspace => can_delete,
        Id::Undo => editing && state.can_undo,
        Id::Redo => editing && state.can_redo,
        Id::PrevService | Id::NextService => list_live && timetable.can_step,
        Id::NextIssue => list_live && timetable.can_next_issue,
        Id::MoveActionUp => list_live && timetable.can_move_action_up,
        Id::MoveActionDown => list_live && timetable.can_move_action_down,
        Id::MoveServiceUp => list_live && timetable.can_move_service_up,
        Id::MoveServiceDown => list_live && timetable.can_move_service_down,
        Id::ToggleGrid
        | Id::ToggleLinkHighlights
        | Id::ToggleDirections
        | Id::ToggleTrackInfo
        | Id::ToggleTrainInfo
        | Id::ToggleTrainTimetable
        | Id::ZoomIn
        | Id::ZoomOut
        | Id::FitToView
        | Id::GoHome => !overlay_open,
        // why: leaving a session throws it away. R and T sit among the signalling keys, so a slip would end it. The switcher's buttons remain the way out.
        // why: a gated mode's key stays live, so that the refusal is said.
        Id::ModeRailway | Id::ModeTimetable => editing,
        Id::ModeOperate => !overlay_open,
        Id::OperateRunPause
        | Id::OperateSlower
        | Id::OperateFaster
        | Id::RouteAuto
        | Id::RouteAutoAll
        | Id::RoutePreferred
        | Id::RouteUnrestricted
        | Id::RouteCancel
        | Id::OperateLog
        | Id::OperateActionsDue => operate_live,
        Id::RouteCallOn => operate_live && state.can_call_on,
        // why: while operating it opens the saves, which hold the session.
        Id::Save => state.mode != AppMode::Operate || state.session_open,
        // why: loading would swap the map under the running session.
        Id::Load => state.mode != AppMode::Operate && !typing_dialog_open,
        // why: the key that opens the reference has to close it, so it cannot be gated on that overlay.
        Id::Help => !typing_dialog_open,
        // why: Escape has to work because an overlay is open.
        Id::Escape => true,
    }
}

pub fn live_shortcuts(state: &ShortcutState) -> Vec<ShortcutId> {
    ShortcutId::ALL
        .into_iter()
        .filter(|&id| is_live(id, state))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeAction {
    None,
    CloseTrainMenu,
    AbandonRoute,
    DisarmRouteCancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EscapeContext {
    pub shortcuts_open: bool,
    pub operate_dialog_open: bool,
    pub train_menu_open: bool,
    pub route_start: bool,
    pub cancel_armed: bool,
}

/// why: an open dialog yields. It already dismisses itself, and cancelling what
/// is underneath would undo work the user never meant to touch.
pub fn resolve_escape(context: &EscapeContext) -> EscapeAction {
    if context.shortcuts_open || context.operate_dialog_open {
        EscapeAction::None
    } else if context.train_menu_open {
        EscapeAction::CloseTrainMenu
    } else if context.route_start {
        EscapeAction::AbandonRoute
    } else if context.cancel_armed {
        EscapeAction::DisarmRouteCancel
    } else {
        EscapeAction::None
    }
}

#[cfg(test)]
mod tests;
