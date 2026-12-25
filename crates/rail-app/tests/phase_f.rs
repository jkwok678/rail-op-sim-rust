//! Headless GPUI integration tests for Phase F (RailOS import/export, tutorials, save format).

#![cfg(test)]

mod common;

use std::{fs, path::PathBuf};

use common::*;
use gpui_kit::{TestAppContext, VisualTestContext, test::TestWindowExt as _};
use rail_app::{
    commands::{Command, Run},
    railos_import::prepare_railos_export,
    railway::Source,
};
use rail_core::{enums::ExitType, track::TrackData};
use rail_session::{
    documents::{DocumentFileFormat, TUTORIAL},
    saves::AppMode,
    tutorials::{BUILD_STEPS, LessonId, TUTORIAL_STEPS},
};

fn said(id: impl Into<gpui_kit::SharedString>, cx: &mut VisualTestContext) -> String {
    let id: gpui_kit::SharedString = id.into();
    cx.update(|window, _| window.find(id).label().unwrap().to_owned())
}

fn dispatch(command: Command, cx: &mut VisualTestContext) {
    cx.dispatch_action(Run(command));
    frame(cx);
}

fn test_data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-data")
        .join(name)
}

#[gpui_kit::test]
fn operate_tutorial_opens_from_welcome_advances_and_ends(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);

    click("home-tutorials", cx);
    assert!(has("tutorials-screen", cx));
    assert_eq!(said("tutorials-title", cx), "Tutorials");

    // Start Lesson 1: Run a railway.
    click("tutorial-start-0", cx);
    assert!(!has("welcome", cx));
    assert!(!has("tutorials-screen", cx));
    assert!(session(&shell, cx).is_some());
    assert!(has("tutorial-card", cx));
    assert_eq!(
        said("tutorial-step", cx),
        format!("Step 1 of {TUTORIAL_STEPS}")
    );
    assert_eq!(said("tutorial-title", cx), "Welcome");

    click("tutorial-next", cx);
    assert_eq!(
        said("tutorial-step", cx),
        format!("Step 2 of {TUTORIAL_STEPS}")
    );

    click("tutorial-end", cx);
    assert!(!has("tutorial-card", cx));
}

#[gpui_kit::test]
fn build_tutorial_reacts_to_edits_and_ends_on_mode_or_document_change(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);

    click("home-tutorials", cx);
    click("tutorial-start-1", cx);
    assert_eq!(
        cx.read(|cx| shell.read(cx).app().read(cx).mode()),
        AppMode::Railway
    );
    assert!(has("tutorial-card", cx));
    assert_eq!(
        said("tutorial-step", cx),
        format!("Step 1 of {BUILD_STEPS}")
    );
    assert_eq!(said("tutorial-title", cx), "Welcome");

    click("tutorial-next", cx);
    assert_eq!(
        said("tutorial-step", cx),
        format!("Step 2 of {BUILD_STEPS}")
    );
    let before = said("tutorial-text", cx);
    assert!(before.contains("EXITLEFT"), "{before}");

    // Place the west exit directly through the editor; the tutorial card should react.
    cx.update(|_, cx| {
        let editor = shell.read(cx).app().read(cx).editor().clone();
        editor.update(cx, |editor, cx| {
            let mut map = editor.map().as_ref().clone();
            map.add_track(
                TrackData::Exit {
                    subtype: ExitType::ExitLeft,
                },
                0,
                0,
            )
            .unwrap();
            editor.load(std::sync::Arc::new(map));
            cx.notify();
        });
    });
    frame(cx);
    let after = said("tutorial-text", cx);
    assert_ne!(after, before);
    assert!(after.contains("straight"), "{after}");

    // Opening another railway ends the active tutorial.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open(
                Source::Scenario {
                    scenario: &TUTORIAL,
                    timetable: TUTORIAL.default_timetable,
                },
                window,
                cx,
            );
        });
    });
    frame(cx);
    // Confirm replace dialog since the map has a track placed.
    if has("replace-confirm", cx) {
        click("replace-confirm", cx);
    }
    assert!(!has("tutorial-card", cx));

    // Restart Build tutorial and confirm switching away ends it.
    dispatch(Command::Tutorial(LessonId::Build), cx);
    if has("replace-confirm", cx) {
        click("replace-confirm", cx);
    }
    assert!(has("tutorial-card", cx));
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open(
                Source::Scenario {
                    scenario: &TUTORIAL,
                    timetable: TUTORIAL.default_timetable,
                },
                window,
                cx,
            );
        });
    });
    frame(cx);
    assert!(!has("tutorial-card", cx));
}

#[gpui_kit::test]
fn railos_import_dialog_loads_lea_valley_and_shows_warnings_banner(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("home-close", cx);

    dispatch(Command::ImportRailos, cx);
    assert!(has("railos-dialog", cx));
    assert_eq!(said("railos-dialog-title", cx), "Import from RailOS");

    let paths = vec![
        test_data("Lea Valley.rly"),
        test_data("Lea Valley Lines 2022.ttb"),
    ];
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.load_railos_files_for_dialog(paths, window, cx);
        });
    });
    frame(cx);

    assert!(has("railos-open", cx));
    assert_eq!(said("railos-warnings-toggle", cx), "2 warnings");
    click("railos-warnings-toggle", cx);
    assert!(has("railos-warnings-toggle-list", cx));

    click("railos-open", cx);
    assert!(!has("railos-dialog", cx));
    assert!(has("import-notice", cx));
    let summary = said("import-notice", cx);
    assert!(summary.contains("2 warnings"), "{summary}");
    assert!(
        cx.read(|cx| shell
            .read(cx)
            .app()
            .read(cx)
            .editor()
            .read(cx)
            .map()
            .total_track())
            > 1000
    );

    // Expand and dismiss the persistent warnings banner.
    click("import-notice-toggle", cx);
    assert!(has("import-notice-toggle-list", cx));
    click("import-notice-dismiss", cx);
    assert!(!has("import-notice", cx));
}

#[gpui_kit::test]
fn railos_export_writes_ttb_matching_converter_and_shows_warnings(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("home-close", cx);

    // Load tutorial railway and switch to timetable mode with an empty timetable (guarantees warning).
    dispatch(Command::Tutorial(LessonId::Timetable), cx);
    assert_eq!(
        cx.read(|cx| shell.read(cx).app().read(cx).mode()),
        AppMode::Timetable
    );
    assert!(has("export-railos", cx));

    let expected = cx.read(|cx| {
        let tt = shell
            .read(cx)
            .app()
            .read(cx)
            .timetable()
            .read(cx)
            .timetable()
            .clone();
        prepare_railos_export(&tt)
    });
    assert!(!expected.warnings.is_empty());

    let out_path = folder.0.join("exported.ttb");
    let out_copy = out_path.clone();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.write_railos_export_to(out_copy, window, cx);
        });
    });
    frame(cx);

    let written = fs::read(&out_path).unwrap();
    assert_eq!(written, expected.bytes);
    assert!(has("import-notice", cx));
    let notice = said("import-notice", cx);
    assert!(notice.contains("exported.ttb exported"), "{notice}");
}

#[gpui_kit::test]
fn save_format_setting_applies_to_new_railways_and_timetables(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("home-close", cx);

    // Default is YAML.
    assert_eq!(
        cx.read(|cx| shell.read(cx).app().read(cx).settings().save_format),
        DocumentFileFormat::Yaml
    );

    dispatch(Command::SaveFormat(DocumentFileFormat::Json), cx);
    assert_eq!(
        cx.read(|cx| shell.read(cx).app().read(cx).settings().save_format),
        DocumentFileFormat::Json
    );

    dispatch(Command::NewRailway, cx);
    let (rail_fmt, tt_fmt) = cx.read(|cx| {
        let app = shell.read(cx).app().read(cx);
        (app.document().format, app.timetable_document().format)
    });
    assert_eq!(rail_fmt, DocumentFileFormat::Json);
    assert_eq!(tt_fmt, DocumentFileFormat::Json);

    dispatch(Command::SaveFormat(DocumentFileFormat::Yaml), cx);
    dispatch(Command::NewRailway, cx);
    let (rail_fmt, tt_fmt) = cx.read(|cx| {
        let app = shell.read(cx).app().read(cx);
        (app.document().format, app.timetable_document().format)
    });
    assert_eq!(rail_fmt, DocumentFileFormat::Yaml);
    assert_eq!(tt_fmt, DocumentFileFormat::Yaml);
}
