//! Every key, what it is called and when it works.
//!
//! why: nothing outside this file contains a key string, so a key cannot drift from what the interface says.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutId {
    ToggleGrid,
    ToggleTrackInfo,
    ToggleTrainInfo,
    ToggleTrainTimetable,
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
    ZoomIn,
    ZoomOut,
    FitToView,
    GoHome,
    Save,
    Load,
    Help,
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutGroup {
    Operate,
    Edit,
    View,
    Display,
    File,
    Help,
}

impl ShortcutGroup {
    /// why: the order the reference overlay shows its headings.
    pub const ALL: [Self; 6] = [
        Self::Operate,
        Self::Edit,
        Self::View,
        Self::Display,
        Self::File,
        Self::Help,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Operate => "Operate",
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
    Shortcut {
        id,
        key,
        mac: badge,
        other: badge,
        label,
        group,
    }
}

impl ShortcutId {
    pub const ALL: [Self; 23] = [
        Self::ToggleGrid,
        Self::ToggleTrackInfo,
        Self::ToggleTrainInfo,
        Self::ToggleTrainTimetable,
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
        Self::ZoomIn,
        Self::ZoomOut,
        Self::FitToView,
        Self::GoHome,
        Self::Save,
        Self::Load,
        Self::Help,
        Self::Escape,
    ];

    pub fn shortcut(self) -> Shortcut {
        use ShortcutGroup::{Display, Edit, File, Help, Operate, View};
        let id = self;
        match self {
            Self::ToggleGrid => plain(id, "g", &["G"], "Show grid", Display),
            Self::ToggleTrackInfo => plain(id, "i", &["I"], "Show track info", Display),
            Self::ToggleTrainInfo => plain(id, "h", &["H"], "Show train info", Display),
            Self::ToggleTrainTimetable => plain(id, "b", &["B"], "Show train timetable", Display),
            // why: route kinds use their initials. The railway tools own the digits RailOS used for them.
            Self::OperateRunPause => plain(id, "p", &["P"], "Run / pause the clock", Operate),
            Self::OperateSlower => plain(id, ",", &[","], "Slow the clock down", Operate),
            Self::OperateFaster => plain(id, ".", &["."], "Speed the clock up", Operate),
            Self::RouteAuto => plain(id, "a", &["A"], "Automatic signals route", Operate),
            Self::RouteAutoAll => Shortcut {
                id,
                key: "shift-a",
                mac: &["⇧", "A"],
                other: &["Shift", "A"],
                label: "Set every automatic signals route",
                group: Operate,
            },
            Self::RoutePreferred => plain(id, "s", &["S"], "Preferred route", Operate),
            Self::RouteUnrestricted => plain(id, "u", &["U"], "Unrestricted route", Operate),
            Self::RouteCallOn => Shortcut {
                id,
                key: "shift-o",
                mac: &["⇧", "O"],
                other: &["Shift", "O"],
                label: "Calling-on signal",
                group: Operate,
            },
            Self::RouteCancel => plain(
                id,
                "c",
                &["C"],
                "Cancel or cut routes (right-click one)",
                Operate,
            ),
            Self::OperateLog => plain(id, "j", &["J"], "Show performance log", Operate),
            Self::OperateActionsDue => plain(id, "k", &["K"], "Show actions due", Operate),
            Self::ZoomIn => plain(id, "=", &["="], "Zoom in", View),
            Self::ZoomOut => plain(id, "-", &["-"], "Zoom out", View),
            Self::FitToView => plain(id, "f", &["F"], "Fit to view", View),
            Self::GoHome => plain(id, "home", &["Home"], "Go to the home view", View),
            Self::Save => Shortcut {
                id,
                key: "secondary-s",
                mac: &["⌘", "S"],
                other: &["Ctrl", "S"],
                label: "Save",
                group: File,
            },
            Self::Load => Shortcut {
                id,
                key: "secondary-o",
                mac: &["⌘", "O"],
                other: &["Ctrl", "O"],
                label: "Load",
                group: File,
            },
            Self::Help => plain(id, "?", &["?"], "Keyboard shortcuts", Help),
            Self::Escape => plain(id, "escape", &["Esc"], "Cancel / back out", Edit),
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
pub const DIALOG_DESCRIPTION: &str = "Hold Space or use the arrow keys to pan; scroll to zoom.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortcutState {
    /// A railway and timetable are open for operating.
    pub session_open: bool,
    /// why: calling-on (§5.13) is offered only while some train can take it.
    pub can_call_on: bool,
    pub operate_dialog_open: bool,
    /// why: a dialog that is saving or replacing the documents is open, so no key may change or reload them behind it.
    pub documents_locked: bool,
    pub shortcuts_open: bool,
}

/// why: mirrors the buttons' disabled states, so a key cannot do what its button refuses.
pub fn is_live(id: ShortcutId, state: &ShortcutState) -> bool {
    // why: the shortcuts overlay has no input, so letters would reach the map behind it.
    let typing_dialog_open = state.operate_dialog_open || state.documents_locked;
    let overlay_open = typing_dialog_open || state.shortcuts_open;
    let operate_live = !overlay_open && state.session_open;
    match id {
        ShortcutId::ToggleGrid
        | ShortcutId::ToggleTrackInfo
        | ShortcutId::ToggleTrainInfo
        | ShortcutId::ToggleTrainTimetable
        | ShortcutId::ZoomIn
        | ShortcutId::ZoomOut
        | ShortcutId::FitToView
        | ShortcutId::GoHome => !overlay_open,
        ShortcutId::OperateRunPause
        | ShortcutId::OperateSlower
        | ShortcutId::OperateFaster
        | ShortcutId::RouteAuto
        | ShortcutId::RouteAutoAll
        | ShortcutId::RoutePreferred
        | ShortcutId::RouteUnrestricted
        | ShortcutId::RouteCancel
        | ShortcutId::OperateLog
        | ShortcutId::OperateActionsDue => operate_live,
        ShortcutId::RouteCallOn => operate_live && state.can_call_on,
        ShortcutId::Save => state.session_open,
        ShortcutId::Load => !typing_dialog_open,
        // why: the key that opens the reference has to close it, so it cannot be gated on that overlay.
        ShortcutId::Help => !typing_dialog_open,
        // why: Escape has to work because an overlay is open.
        ShortcutId::Escape => true,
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
