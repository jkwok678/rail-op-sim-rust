//! Building a railway and operating it: the modes, the keys, the clipboard, the file and the autosave.

#![cfg(test)]

mod common;

use std::{fs, path::PathBuf};

use common::*;
use gpui_kit::{
    ClipboardItem, Entity, Modifiers, TestAppContext, VisualTestContext, test::TestWindowExt as _,
};
use rail_app::{
    camera::{CELL_SIZE, vec2},
    commands::{Command, Run},
    menus::{self, MenuState},
    shell::Shell,
};
use rail_core::{
    map::RailMap,
    track::{SignalAspect, Subtype, TrackKind},
};
use rail_editor::{Editor, pieces::Piece, tools::Tool};
use rail_session::{
    documents::{OperateBlocked, SCENARIOS},
    messages::FromEngine,
    saves::{AUTOSAVE_ID, AUTOSAVE_NAME, AppMode},
};

fn said(id: impl Into<gpui_kit::SharedString>, cx: &mut VisualTestContext) -> String {
    let id: gpui_kit::SharedString = id.into();
    cx.update(|window, _| window.find(id).label().unwrap().to_owned())
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    frame(cx);
}

fn mode(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> AppMode {
    cx.read(|cx| shell.read(cx).app().read(cx).mode())
}

fn editor<R>(shell: &Entity<Shell>, cx: &mut VisualTestContext, read: impl Fn(&Editor) -> R) -> R {
    cx.read(|cx| read(shell.read(cx).app().read(cx).editor().read(cx)))
}

fn elements(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    editor(shell, cx, |editor| editor.report().total)
}

/// Chooses a straight from the palette.
fn choose_straight(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let straight = Subtype::of_kind(TrackKind::Straight)
        .into_iter()
        .find(|subtype| subtype.as_str() == "STRAIGHTH")
        .unwrap();
    cx.update(|_, cx| {
        let editor = shell.read(cx).app().read(cx).editor().clone();
        editor.update(cx, |editor, cx| {
            editor.piece = Some(Piece::Track(straight, SignalAspect::FourAspect));
            cx.notify();
        });
    });
    frame(cx);
}

fn click_cell(shell: &Entity<Shell>, gx: i32, gy: i32, cx: &mut VisualTestContext) {
    frame(cx);
    let at = cx.read(|cx| {
        let map = shell.read(cx).map().read(cx);
        let screen = map
            .camera()
            .world_to_screen(vec2(f64::from(gx) * CELL_SIZE, -f64::from(gy) * CELL_SIZE));
        map.bounds().origin
            + gpui_kit::point(gpui_kit::px(screen.x as f32), gpui_kit::px(screen.y as f32))
    });
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    frame(cx);
}

/// A new railway with a line of three straights, as a player lays it.
fn build(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    click("home-new", cx);
    keys("2", cx);
    choose_straight(shell, cx);
    for gx in 0..3 {
        click_cell(shell, gx, 0, cx);
    }
    assert_eq!(elements(shell, cx), 3);
}

/// A view of a clock that has started.
fn running_view() -> FromEngine {
    let scenario = SCENARIOS.first().unwrap();
    let (railway, timetable) =
        rail_session::documents::load_scenario(scenario, scenario.default_timetable).unwrap();
    let mut engine = rail_sim::engine::Engine::new(rail_sim::engine::EngineOptions::new(
        &railway.map,
        timetable.timetable.as_ref().clone(),
    ))
    .unwrap();
    engine.handle(rail_sim::types::SimCommand::Run);
    engine.advance(60.0);
    FromEngine::View(engine.view().into())
}

#[gpui_kit::test]
fn a_new_railway_starts_empty_and_says_why_it_cannot_be_operated(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
    click("home-new", cx);
    assert!(!has("welcome", cx));
    assert_eq!(elements(&shell, cx), 0);
    assert!(has("mode-switcher", cx));
    assert!(!has("needed", cx));

    keys("o", cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
    assert_eq!(
        said("needed", cx),
        OperateBlocked::NoRailway.notice(AppMode::Operate)
    );
    click("dismiss-needed", cx);
    assert!(!has("needed", cx));
    click("mode-operate", cx);
    assert!(has("needed", cx));
    assert!(session(&shell, cx).is_none());
}

#[gpui_kit::test]
fn track_is_laid_undone_and_deleted_with_the_keys(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    build(&shell, cx);
    cx.read(|cx| {
        let editor = shell.read(cx).app().read(cx).editor().read(cx);
        let menus = menus::menu_bar(&MenuState {
            undo: editor.history().undo_label(),
            ..MenuState::default()
        });
        assert!(menus.iter().any(|menu| menu.name == "Edit"));
    });

    keys("secondary-z", cx);
    assert_eq!(elements(&shell, cx), 2);
    keys("secondary-shift-z", cx);
    assert_eq!(elements(&shell, cx), 3);

    keys("1", cx);
    click_cell(&shell, 2, 0, cx);
    keys("backspace", cx);
    assert_eq!(elements(&shell, cx), 2);
    keys("secondary-z", cx);
    click_cell(&shell, 2, 0, cx);
    keys("delete", cx);
    assert_eq!(elements(&shell, cx), 2);

    for (key, tool) in ["1", "2", "3", "4", "5"].into_iter().zip(Tool::ALL) {
        keys(key, cx);
        assert_eq!(editor(&shell, cx, Editor::tool), tool);
    }
    // why: directions are set on a finished railway only, and this line has open ends.
    keys("6", cx);
    assert_eq!(editor(&shell, cx, Editor::tool), Tool::Section);
}

#[gpui_kit::test]
fn the_view_keys_change_what_the_map_shows(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    build(&shell, cx);
    let settings = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        cx.read(|cx| *shell.read(cx).app().read(cx).settings())
    };
    let before = settings(&shell, cx);
    keys("g", cx);
    assert_ne!(settings(&shell, cx).show_grid, before.show_grid);
    keys("d", cx);
    assert_ne!(settings(&shell, cx).show_directions, before.show_directions);
    assert_eq!(
        editor(&shell, cx, |editor| editor.show_directions),
        settings(&shell, cx).show_directions
    );
    let links = editor(&shell, cx, |editor| editor.show_link_highlights);
    keys("l", cx);
    assert_ne!(editor(&shell, cx, |e| e.show_link_highlights), links);

    keys("shift-h", cx);
    assert!(editor(&shell, cx, |editor| editor.map().home().is_some()));
}

#[gpui_kit::test]
fn a_piece_goes_by_way_of_the_clipboard(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    build(&shell, cx);
    keys("1", cx);
    let area = rail_core::map::MapArea {
        left: 0,
        bottom: 0,
        right: 2,
        top: 0,
    };
    let select = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let editor = shell.read(cx).app().read(cx).editor().clone();
            editor.update(cx, |editor, cx| {
                editor.selected_area = Some(area);
                cx.notify();
            });
        });
        frame(cx);
    };
    select(&shell, cx);
    keys("secondary-c", cx);
    let copied = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap();
    assert!(copied.contains("rail-op-sim/piece"), "{copied}");
    keys("secondary-v", cx);
    assert!(editor(&shell, cx, |editor| editor.held.is_some()));
    keys("escape", cx);
    assert!(editor(&shell, cx, |editor| editor.held.is_none()));

    // why: rubbish from elsewhere leaves the editor's own copy to be pasted.
    cx.write_to_clipboard(ClipboardItem::new_string("not a piece".to_owned()));
    keys("secondary-v", cx);
    assert!(editor(&shell, cx, |editor| editor.held.is_some()));
    keys("escape", cx);

    select(&shell, cx);
    keys("secondary-x", cx);
    // why: a cut piece stays where it was until it is put down somewhere else.
    click_cell(&shell, 0, 3, cx);
    assert!(editor(&shell, cx, |editor| editor
        .map()
        .track_at(0, 3)
        .is_some()));
    assert!(editor(&shell, cx, |editor| editor
        .map()
        .track_at(0, 0)
        .is_none()));
    keys("secondary-z", cx);
    assert!(editor(&shell, cx, |editor| editor
        .map()
        .track_at(0, 0)
        .is_some()));
}

#[gpui_kit::test]
fn the_railway_is_saved_to_one_file_and_again_to_it(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    build(&shell, cx);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "rail-modes-{}.json",
        rail_session::saves::new_save_id()
    ));
    let read = |path: &PathBuf| {
        let text = fs::read_to_string(path).unwrap();
        assert!(
            text.trim_start().starts_with('{'),
            "written as its name says"
        );
        RailMap::from_yaml(&text).unwrap().tracks().count()
    };

    keys("secondary-s", cx);
    assert!(cx.did_prompt_for_new_path());
    let chosen = path.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    frame(cx);
    assert_eq!(read(&path), 3);

    keys("2", cx);
    click_cell(&shell, 3, 0, cx);
    keys("secondary-s", cx);
    assert!(!cx.did_prompt_for_new_path());
    assert_eq!(read(&path), 4);

    cx.dispatch_action(Run(Command::SaveRailwayAs));
    frame(cx);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    frame(cx);
    let _ = fs::remove_file(&path);
}

#[gpui_kit::test]
fn a_railway_alone_is_autosaved_and_an_empty_one_is_not(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    click("home-new", cx);
    pass(cx);
    {
        let (_, cx) = window(&folder.0, None, &mut cx.cx);
        assert!(!has("resume", cx), "an empty railway is not offered");
    }

    keys("2", cx);
    choose_straight(&shell, cx);
    click_cell(&shell, 0, 0, cx);
    pass(cx);
    let save = folder.store().read(AUTOSAVE_ID).unwrap();
    assert_eq!(save.record.mode, AppMode::Railway);
    assert_eq!(save.documents.railway.tracks().count(), 1);

    // why: a new railway over built work asks first, and can keep a copy.
    cx.dispatch_action(Run(Command::NewRailway));
    frame(cx);
    assert_eq!(said("replace-work", cx), "Start a new railway?");
    click("replace-copy", cx);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    frame(cx);
    click("replace-cancel", cx);
    assert_eq!(elements(&shell, cx), 1);
    cx.dispatch_action(Run(Command::NewRailway));
    frame(cx);
    click("replace-confirm", cx);
    assert_eq!(elements(&shell, cx), 0);
}

#[gpui_kit::test]
fn a_saved_railway_is_resumed_to_be_built_on(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    {
        let (shell, cx) = window(&folder.0, None, cx);
        build(&shell, cx);
        pass(cx);
    }
    let (shell, cx) = window(&folder.0, None, cx);
    click("resume", cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
    assert_eq!(elements(&shell, cx), 3);
}

#[gpui_kit::test]
fn leaving_a_started_session_asks_first(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("home-operate", cx);
    click(format!("play-{}", SCENARIOS.first().unwrap().id), cx);
    assert_eq!(mode(&shell, cx), AppMode::Operate);
    let elements_before = elements(&shell, cx);

    // why: nothing of the railway can be changed while it is operated.
    keys("2", cx);
    assert_eq!(editor(&shell, cx, Editor::tool), Tool::Select);
    keys("secondary-z", cx);
    keys("r", cx);
    assert_eq!(
        mode(&shell, cx),
        AppMode::Operate,
        "R is dead while operating"
    );

    fake.say(running_view(), cx);
    click("mode-railway", cx);
    assert!(has("leave-operate", cx));
    keys("escape", cx);
    assert_eq!(mode(&shell, cx), AppMode::Operate);
    assert_eq!(fake.ended.get(), 0);

    click("mode-railway", cx);
    click("replace-confirm", cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
    assert!(session(&shell, cx).is_none());
    assert_eq!(fake.ended.get(), 1);
    assert_eq!(elements(&shell, cx), elements_before);

    keys("o", cx);
    assert_eq!(mode(&shell, cx), AppMode::Operate);
    assert!(session(&shell, cx).is_some());
    assert_eq!(fake.sources.borrow().len(), 2);
    assert!(fake.sources.borrow()[1].snapshot.is_none());
}

#[gpui_kit::test]
fn a_finished_railway_takes_directions_and_is_replaced_from_the_status_bar(
    cx: &mut TestAppContext,
) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open(rail_app::railway::Source::Bundled, window, cx);
        });
    });
    frame(cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);

    keys("6", cx);
    assert_eq!(editor(&shell, cx, Editor::tool), Tool::Direction);
    let direction = editor(&shell, cx, |editor| editor.direction.mode);
    keys("e", cx);
    assert!(editor(&shell, cx, |editor| editor.direction.mode) != direction);

    click("new-railway", cx);
    click("replace-confirm", cx);
    assert_eq!(elements(&shell, cx), 0);
    assert_eq!(
        cx.window_title().as_deref(),
        Some("New railway \u{2014} rail-op-sim")
    );
}

#[gpui_kit::test]
fn a_new_railway_over_a_session_on_offer_asks_first(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    let (shell, cx) = window(&folder.0, None, cx);
    click("home-new", cx);
    assert!(said("lost Operating session", cx).contains("\u{2014} at "));
    keys("escape", cx);
    assert!(has("resume", cx));
    click("home-new", cx);
    click("replace-confirm", cx);
    assert_eq!(elements(&shell, cx), 0);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
}
