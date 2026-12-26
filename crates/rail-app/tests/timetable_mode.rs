//! Timetable mode in the window: getting there, keeping what is written, the files and the map.

#![cfg(test)]

mod common;

use std::{fs, path::PathBuf, sync::Arc};

use common::*;
use gpui_kit::{
    Entity, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, px, size,
    test::TestWindowExt as _,
};
use rail_app::{
    camera::{CELL_SIZE, vec2},
    commands::{Command, Run},
    railway::Source,
    shell::{Shell, TimetableExport},
};
use rail_core::timetable::{Action, Repeat, Timetable};
use rail_editor::timetable::{PendingCellPick, PickField, TimetableEditor};
use rail_session::{
    documents::{OperateBlocked, SCENARIOS, open_timetable},
    saves::{AUTOSAVE_ID, AUTOSAVE_NAME, AppMode, new_save_id},
};

/// A folder of the test's own for the files it writes.
struct Files(PathBuf);

impl Files {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("rail-timetable-{}", new_save_id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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

fn written<R>(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    read: impl Fn(&TimetableEditor) -> R,
) -> R {
    cx.read(|cx| read(shell.read(cx).app().read(cx).timetable().read(cx)))
}

fn timetable(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Arc<Timetable> {
    written(shell, cx, |editor| Arc::clone(editor.timetable()))
}

fn title(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    timetable(shell, cx).title.clone().unwrap_or_default()
}

fn elements(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    cx.read(|cx| {
        let editor = shell.read(cx).app().read(cx).editor().read(cx);
        editor.report().total
    })
}

/// Types at the end of the timetable's title, and leaves the box.
fn retitle(text: &str, cx: &mut VisualTestContext) {
    click("timetable-title", cx);
    cx.simulate_keystrokes("end");
    cx.simulate_input(text);
    cx.update(|window, cx| window.blur(cx));
    frame(cx);
}

/// A scenario played, then taken to its timetable.
fn writing(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    click("home-operate", cx);
    click(format!("play-{}", SCENARIOS.first().unwrap().id), cx);
    // why: T is dead while operating, as on the web.
    keys("t", cx);
    assert_eq!(mode(shell, cx), AppMode::Operate);
    click("mode-timetable", cx);
    assert_eq!(mode(shell, cx), AppMode::Timetable);
    assert!(has("timetable-editor", cx));
}

fn opened(shell: &Entity<Shell>, source: Source, cx: &mut VisualTestContext) {
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.open(source, window, cx)));
    frame(cx);
}

fn run(command: Command, cx: &mut VisualTestContext) {
    cx.dispatch_action(Run(command));
    frame(cx);
}

fn choose_path(path: PathBuf, cx: &mut VisualTestContext) {
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(move |_| Some(path));
    frame(cx);
}

/// A piece of track in view near the middle of the map, clear of what lies over it.
fn visible_track(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> ((i32, i32), Point<Pixels>) {
    frame(cx);
    cx.read(|cx| {
        let view = shell.read(cx).map().read(cx);
        let bounds = view.bounds();
        let editor = shell.read(cx).app().read(cx).editor().read(cx);
        editor
            .map()
            .tracks()
            .map(|track| {
                let (x, y) = (track.1.x, track.1.y);
                let screen = view
                    .camera()
                    .world_to_screen(vec2(f64::from(x) * CELL_SIZE, -f64::from(y) * CELL_SIZE));
                let at = bounds.origin + point(px(screen.x as f32), px(screen.y as f32));
                ((x, y), at)
            })
            .min_by_key(|(_, at)| {
                let off = *at - bounds.center();
                (f32::from(off.x).abs() + f32::from(off.y).abs()) as u32
            })
            .unwrap()
    })
}

fn click_at(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    frame(cx);
}

#[gpui_kit::test]
fn the_third_mode_needs_a_finished_railway_and_the_notice_goes_with_the_reason(
    cx: &mut TestAppContext,
) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    click("home-new", cx);

    keys("t", cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
    assert_eq!(
        said("needed", cx),
        OperateBlocked::NoRailway.notice(AppMode::Timetable)
    );
    click("dismiss-needed", cx);
    click("mode-timetable", cx);
    assert!(has("needed", cx));

    opened(&shell, Source::Bundled, cx);
    assert!(!has("needed", cx), "the reason has gone");
    keys("t", cx);
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    assert!(has("timetable-editor", cx));
    keys("r", cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
    assert!(!has("timetable-editor", cx));
    click("mode-timetable", cx);
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
}

#[gpui_kit::test]
fn letters_typed_into_a_field_are_not_keys(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    writing(&shell, cx);
    let before = title(&shell, cx);
    retitle("tro", cx);
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    assert_eq!(title(&shell, cx), format!("{before}tro"));
}

#[gpui_kit::test]
fn an_edit_is_kept_and_resumed_in_timetable_mode(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let edited;
    {
        let (shell, cx) = window(&folder.0, Some(&fake), cx);
        writing(&shell, cx);
        retitle(" (late)", cx);
        edited = title(&shell, cx);
        pass(cx);
    }
    let save = folder.store().read(AUTOSAVE_ID).unwrap();
    assert_eq!(save.record.mode, AppMode::Timetable);
    assert_eq!(save.documents.timetable.title.as_ref(), Some(&edited));

    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("resume", cx);
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    assert_eq!(title(&shell, cx), edited);
}

#[gpui_kit::test]
fn a_session_is_not_resumed_on_an_edited_timetable(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("resume", cx);
    assert!(fake.sources.borrow()[0].snapshot.is_some());
    click("mode-timetable", cx);
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    retitle(" (changed)", cx);
    pass(cx);
    let save = folder.store().read(AUTOSAVE_ID).unwrap();
    assert!(
        save.operate.is_none(),
        "the session was of another timetable"
    );

    keys("o", cx);
    assert_eq!(mode(&shell, cx), AppMode::Operate);
    assert!(fake.sources.borrow().last().unwrap().snapshot.is_none());
}

#[gpui_kit::test]
fn undo_takes_back_only_what_the_mode_shows(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    writing(&shell, cx);
    let before = title(&shell, cx);
    let whole = elements(&shell, cx);
    retitle("!", cx);

    // why: a track taken up in railway mode, so that there is something there to undo.
    keys("r", cx);
    let (_, at) = visible_track(&shell, cx);
    click_at(at, cx);
    keys("delete", cx);
    assert_eq!(elements(&shell, cx), whole - 1);

    keys("secondary-z", cx);
    assert_eq!(elements(&shell, cx), whole);
    assert_eq!(title(&shell, cx), format!("{before}!"));
    keys("secondary-shift-z", cx);
    keys("secondary-z", cx);

    keys("t", cx);
    keys("secondary-z", cx);
    assert_eq!(title(&shell, cx), before);
    assert_eq!(elements(&shell, cx), whole);
    keys("secondary-shift-z", cx);
    assert_eq!(title(&shell, cx), format!("{before}!"));
    click("timetable-undo", cx);
    assert_eq!(title(&shell, cx), before);
}

#[gpui_kit::test]
fn the_timetable_is_saved_to_its_file_and_exported(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let files = Files::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    writing(&shell, cx);
    let services = timetable(&shell, cx).services.len();

    let yaml = files.0.join("mine.yaml");
    keys("secondary-s", cx);
    choose_path(yaml.clone(), cx);
    assert_eq!(
        open_timetable(&yaml).unwrap().timetable.services.len(),
        services
    );

    retitle(" again", cx);
    keys("secondary-s", cx);
    assert!(!cx.did_prompt_for_new_path(), "written to the same file");
    assert_eq!(
        open_timetable(&yaml).unwrap().timetable.title,
        timetable(&shell, cx).title
    );

    let json = files.0.join("other.json");
    run(Command::SaveTimetableAs, cx);
    choose_path(json.clone(), cx);
    assert!(fs::read_to_string(&json).unwrap().starts_with('{'));

    for (id, name) in [
        ("export-text-list", "list.txt"),
        ("export-spreadsheet", "sheet.csv"),
    ] {
        let path = files.0.join(name);
        click(id, cx);
        choose_path(path.clone(), cx);
        assert!(!fs::read_to_string(&path).unwrap().is_empty());
    }

    let menu = files.0.join("menu.txt");
    run(Command::Export(TimetableExport::TextList), cx);
    choose_path(menu.clone(), cx);
    assert!(menu.exists());

    // Far more runs than could ever be made: nothing is written, and the window still draws.
    let editor = cx.read(|cx| shell.read(cx).app().read(cx).timetable().clone());
    let held = timetable(&shell, cx);
    cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            // why: linked services must repeat alike, so every one is given the same.
            for service in &held.services {
                let repeat = Repeat {
                    interval_minutes: 5.,
                    headcode_increment: 0,
                    count: 9_007_199_254_740_991,
                };
                editor.set_repeat(&service.reference, Some(repeat), None);
            }
            editor.select_service(held.services.first().map(|s| s.reference.as_str()), None);
            cx.notify();
        });
    });
    frame(cx);
    for id in ["export-text-list", "export-spreadsheet"] {
        let why = cx.update(|window, _| window.find(id).description().unwrap().to_owned());
        assert!(
            why.ends_with("The timetable has more than 20,000 runs in all."),
            "{why}"
        );
        click(id, cx);
        assert!(!cx.did_prompt_for_new_path(), "too many runs to write");
    }
    run(Command::Export(TimetableExport::Spreadsheet), cx);
    assert!(!cx.did_prompt_for_new_path(), "too many runs to write");

    run(Command::ClearTimetable, cx);
    assert_eq!(said("replace-work", cx), "Clear the timetable?");
    click("replace-confirm", cx);
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    assert!(timetable(&shell, cx).services.is_empty());
    click("export-text-list", cx);
    assert!(!cx.did_prompt_for_new_path(), "nothing fit to write");
}

#[gpui_kit::test]
fn a_cell_is_picked_on_the_map_or_the_pick_given_up(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    writing(&shell, cx);
    let held = timetable(&shell, cx);
    let (service_ref, action_index) = held
        .services
        .iter()
        .find_map(|service| {
            let at = service
                .actions
                .iter()
                .position(|action| matches!(action, Action::StartNew(_)))?;
            Some((service.reference.clone(), at))
        })
        .unwrap();
    let pick = |cx: &mut VisualTestContext| {
        let pick = PendingCellPick {
            service_ref: service_ref.clone(),
            action_index,
            field: PickField::Rear,
            exit_index: None,
        };
        cx.update(|_, cx| {
            let editor = shell.read(cx).app().read(cx).timetable().clone();
            editor.update(cx, |editor, cx| {
                editor.begin_cell_pick(pick);
                cx.notify();
            });
        });
        frame(cx);
    };
    let picking = |cx: &mut VisualTestContext| {
        written(&shell, cx, |editor| editor.pending_cell_pick().is_some())
    };
    let whole = elements(&shell, cx);

    pick(cx);
    assert!(!has("cell-pick", cx), "the panel says so in a wide window");
    keys("escape", cx);
    assert!(!picking(cx) && !has("cell-pick", cx));
    assert!(Arc::ptr_eq(&held, &timetable(&shell, cx)));

    pick(cx);
    let (cell, at) = visible_track(&shell, cx);
    click_at(at, cx);
    assert!(!picking(cx) && !has("cell-pick", cx));
    let service = timetable(&shell, cx)
        .services
        .iter()
        .find(|service| service.reference == service_ref)
        .cloned()
        .unwrap();
    let Some(Action::StartNew(started)) = service.actions.get(action_index) else {
        unreachable!("the action is as it was");
    };
    assert_eq!((started.rear.gx, started.rear.gy), cell);
    assert_eq!(elements(&shell, cx), whole);

    // why: in a narrow window the panel lies over the map, so a pick puts it away.
    cx.simulate_resize(size(px(700.), px(800.)));
    frame(cx);
    assert!(has("timetable-editor", cx));
    pick(cx);
    assert!(!has("timetable-editor", cx) && has("cell-pick", cx));
    click("cell-pick-cancel", cx);
    assert!(has("timetable-editor", cx));

    pick(cx);
    keys("r", cx);
    assert!(!picking(cx), "leaving the mode gives the pick up");
}

#[gpui_kit::test]
fn another_timetable_is_asked_about_and_its_errors_are_told(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let files = Files::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    writing(&shell, cx);
    retitle(" mine", cx);
    let mine = title(&shell, cx);

    let mut broken = timetable(&shell, cx).as_ref().clone();
    let twice = broken.services[0].clone();
    broken.services.push(twice);
    let path = files.0.join("broken.yaml");
    fs::write(&path, broken.to_yaml().unwrap()).unwrap();

    keys("secondary-o", cx);
    let chosen = path.clone();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    frame(cx);
    assert_eq!(said("replace-work", cx), "Open this timetable?");
    assert_eq!(title(&shell, cx), mine, "nothing is replaced yet");
    click("replace-confirm", cx);

    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    assert!(said("timetable-load-error", cx).starts_with("Timetable loaded with"));
    assert!(written(&shell, cx, |editor| !editor.issues().is_empty()));
    cx.update(|window, cx| window.click(("issue", 0_usize), cx));
    frame(cx);
    assert!(written(&shell, cx, |editor| editor
        .selected_service()
        .is_some()));

    keys("r", cx);
    assert!(has("timetable-problem-text", cx));
    click("mode-timetable", cx);
    click("dismiss-load-error", cx);
    assert!(!has("timetable-load-error", cx));
}

#[gpui_kit::test]
fn a_long_title_pushes_no_button_out_of_the_panel(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    writing(&shell, cx);
    retitle(&" and on".repeat(40), cx);
    cx.update(|window, _| {
        let panel = window.find("timetable-editor").bounds();
        for id in ["timetable-undo", "timetable-redo", "analyse-timetable"] {
            let button = window.find(id).bounds();
            assert!(button.right() <= panel.right(), "{id}");
        }
    });
}

#[gpui_kit::test]
fn the_modes_can_be_changed_in_a_narrow_window(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    writing(&shell, cx);
    cx.simulate_resize(size(px(900.), px(800.)));
    frame(cx);
    assert!(has("timetable-editor", cx));
    click("mode-railway", cx);
    assert_eq!(mode(&shell, cx), AppMode::Railway);
}

#[gpui_kit::test]
fn the_welcome_screen_starts_a_timetable_on_a_finished_railway(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    {
        let (shell, cx) = window(&folder.0, Some(&fake), cx);
        click("home-new-timetable", cx);
        assert_eq!(
            said("timetable-current-description", cx),
            "Build a railway first"
        );
        click("timetable-current", cx);
        assert_eq!(mode(&shell, cx), AppMode::Railway);
        assert!(has("timetable-screen", cx));
        keys("escape", cx);
        assert!(has("welcome", cx));
        writing(&shell, cx);
        pass(cx);
    }

    // why: the railway is only on offer to resume, and is kept, so only the services are at stake.
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    assert_eq!(elements(&shell, cx), 0);
    click("home-new-timetable", cx);
    assert!(
        said("timetable-current-description", cx).ends_with(" track elements, ready for services.")
    );
    click("timetable-current", cx);
    assert!(has("replace-confirm", cx));
    click("replace-confirm", cx);
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    assert!(elements(&shell, cx) > 0);
    assert!(timetable(&shell, cx).services.is_empty());
}

#[gpui_kit::test]
fn the_welcome_screen_starts_a_timetable_on_a_railway_file(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    let files = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/llandudno-junction");
    click("home-new-timetable", cx);
    click("timetable-open", cx);
    let wrong = files.join("timetables/fri-0700-1100.yaml");
    cx.simulate_path_prompt_response(|_| Some(vec![wrong]));
    frame(cx);
    assert!(said("welcome-problem", cx).starts_with("Pick a railway file"));

    click("timetable-open", cx);
    let railway = files.join("railway.yaml");
    cx.simulate_path_prompt_response(|_| Some(vec![railway]));
    frame(cx);
    assert!(!has("timetable-screen", cx));
    assert_eq!(mode(&shell, cx), AppMode::Timetable);
    assert!(elements(&shell, cx) > 0);
    assert!(timetable(&shell, cx).services.is_empty());
}
