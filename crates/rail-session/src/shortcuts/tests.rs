use super::ShortcutId as Id;
use super::*;

const OPERATE_KEYS: [Id; 10] = [
    Id::OperateRunPause,
    Id::OperateSlower,
    Id::OperateFaster,
    Id::RouteAuto,
    Id::RouteAutoAll,
    Id::RoutePreferred,
    Id::RouteUnrestricted,
    Id::RouteCancel,
    Id::OperateLog,
    Id::OperateActionsDue,
];

fn operating() -> ShortcutState {
    ShortcutState {
        mode: AppMode::Operate,
        session_open: true,
        ..ShortcutState::default()
    }
}

/// The railway editor with a step either way and a joined railway.
fn editing() -> ShortcutState {
    ShortcutState {
        can_undo: true,
        can_redo: true,
        railway_connected: true,
        ..ShortcutState::default()
    }
}

#[test]
fn leaves_the_railway_tools_live_only_while_editing_the_railway() {
    for id in [
        Id::ToolAdd,
        Id::ToolDirection,
        Id::Undo,
        Id::SetHome,
        Id::Paste,
    ] {
        assert!(is_live(id, &editing()), "{id:?}");
        let operate = ShortcutState {
            mode: AppMode::Operate,
            ..editing()
        };
        assert!(!is_live(id, &operate), "{id:?}");
    }
    assert!(is_live(Id::ModeRailway, &editing()));
    assert!(!is_live(Id::ModeRailway, &operating()));
    assert!(is_live(Id::ModeOperate, &editing()));
}

#[test]
fn holds_back_what_has_nothing_to_act_on() {
    let bare = ShortcutState::default();
    for id in [
        Id::ToolDirection,
        Id::ToggleEraseMode,
        Id::Undo,
        Id::Redo,
        Id::Cut,
        Id::Copy,
        Id::DeleteElement,
        Id::DeleteElementBackspace,
    ] {
        assert!(!is_live(id, &bare), "{id:?}");
    }
    assert!(is_live(Id::Paste, &bare));
    let direction = ShortcutState {
        direction_tool: true,
        ..bare
    };
    assert!(is_live(Id::ToggleEraseMode, &direction));
}

#[test]
fn offers_delete_for_a_selection_and_cut_and_copy_for_an_area() {
    let element = ShortcutState {
        element_selected: true,
        ..editing()
    };
    assert!(is_live(Id::DeleteElement, &element));
    assert!(!is_live(Id::Copy, &element));
    let area = ShortcutState {
        area_selected: true,
        ..editing()
    };
    for id in [
        Id::Cut,
        Id::Copy,
        Id::DeleteElement,
        Id::DeleteElementBackspace,
    ] {
        assert!(is_live(id, &area), "{id:?}");
        for blocked in [
            ShortcutState {
                shortcuts_open: true,
                ..area
            },
            ShortcutState {
                edit_dialog_open: true,
                ..area
            },
            ShortcutState {
                documents_locked: true,
                ..area
            },
            ShortcutState {
                mode: AppMode::Operate,
                ..area
            },
        ] {
            assert!(!is_live(id, &blocked), "{id:?} {blocked:?}");
        }
    }
    let held = ShortcutState {
        piece_held: true,
        ..area
    };
    assert!(!is_live(Id::DeleteElement, &held));
}

#[test]
fn binds_no_key_twice() {
    let mut keys: Vec<_> = Id::ALL.map(|id| id.shortcut().key).to_vec();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), Id::ALL.len());
}

#[test]
fn keeps_each_entrys_id_and_lists_it_under_one_group() {
    for id in Id::ALL {
        assert_eq!(id.shortcut().id, id);
    }
    let listed = ShortcutGroup::ALL
        .into_iter()
        .flat_map(shortcuts_in_group)
        .count();
    assert_eq!(listed, Id::ALL.len());
}

#[test]
fn writes_keys_for_each_platform() {
    let save = Id::Save.shortcut();
    assert_eq!(save.display(true), "⌘ S");
    assert_eq!(save.display(false), "Ctrl+S");
    assert_eq!(save.keys(true), ["⌘", "S"]);
    assert_eq!(Id::Help.shortcut().display(true), "?");
    assert_eq!(Id::ZoomOut.shortcut().keys(true), ["-"]);
    assert_eq!(Id::Escape.shortcut().display(false), "Esc");
}

#[test]
fn arms_the_signalling_keys_only_with_a_session() {
    for id in OPERATE_KEYS {
        assert!(is_live(id, &operating()), "{id:?}");
        assert!(!is_live(id, &ShortcutState::default()), "{id:?}");
    }
    assert!(is_live(Id::Load, &ShortcutState::default()));
    assert!(is_live(Id::Save, &ShortcutState::default()));
    assert!(!is_live(Id::Load, &operating()));
}

#[test]
fn offers_calling_on_only_when_a_train_can_take_it() {
    assert!(!is_live(Id::RouteCallOn, &operating()));
    let waiting = ShortcutState {
        can_call_on: true,
        ..operating()
    };
    assert!(is_live(Id::RouteCallOn, &waiting));
}

#[test]
fn keeps_keys_quiet_behind_an_overlay_or_dialog() {
    let overlay = ShortcutState {
        shortcuts_open: true,
        ..operating()
    };
    assert_eq!(live_shortcuts(&overlay), [Id::Save, Id::Escape, Id::Help]);
    let dialog = ShortcutState {
        operate_dialog_open: true,
        ..operating()
    };
    assert_eq!(live_shortcuts(&dialog), [Id::Save, Id::Escape]);
    let writing = ShortcutState {
        shortcuts_open: true,
        ..editing()
    };
    assert_eq!(
        live_shortcuts(&writing),
        [Id::Save, Id::Load, Id::Escape, Id::Help]
    );
}

#[test]
fn backs_out_of_the_innermost_thing_first() {
    let all = EscapeContext {
        shortcuts_open: false,
        operate_dialog_open: false,
        train_menu_open: true,
        route_start: true,
        cancel_armed: true,
    };
    assert_eq!(resolve_escape(&all), EscapeAction::CloseTrainMenu);
    let route = EscapeContext {
        train_menu_open: false,
        ..all
    };
    assert_eq!(resolve_escape(&route), EscapeAction::AbandonRoute);
    let cancel = EscapeContext {
        route_start: false,
        ..route
    };
    assert_eq!(resolve_escape(&cancel), EscapeAction::DisarmRouteCancel);
    let dialog = EscapeContext {
        operate_dialog_open: true,
        ..all
    };
    assert_eq!(resolve_escape(&dialog), EscapeAction::None);
}
