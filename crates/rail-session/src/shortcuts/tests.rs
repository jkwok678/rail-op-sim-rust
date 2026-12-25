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
        session_open: true,
        ..ShortcutState::default()
    }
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
    assert!(!is_live(Id::Save, &ShortcutState::default()));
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
    assert_eq!(
        live_shortcuts(&overlay),
        [Id::Save, Id::Load, Id::Help, Id::Escape]
    );
    let dialog = ShortcutState {
        operate_dialog_open: true,
        ..operating()
    };
    assert_eq!(live_shortcuts(&dialog), [Id::Save, Id::Escape]);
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
