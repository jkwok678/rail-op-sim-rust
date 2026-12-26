//! The welcome screen and the saves dialog, as a player uses them.

#![cfg(test)]

mod common;

use std::{fs, path::PathBuf};

use common::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt as _};
use rail_app::{
    commands::{Command, Run},
    railway::Source,
    shell::Shell,
};
use rail_session::{
    documents::SCENARIOS,
    messages::{FromEngine, ToEngine},
    saves::{
        AUTOSAVE_ID, AUTOSAVE_NAME, AppMode, SaveContents, SavedDocuments, session_lost_message,
    },
};
use rail_sim::types::{CommandResult, RunState};

pub fn said(id: impl Into<gpui_kit::SharedString>, cx: &mut VisualTestContext) -> String {
    let id: gpui_kit::SharedString = id.into();
    cx.update(|window, _| window.find(id).label().unwrap().to_owned())
}

pub fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    frame(cx);
}

fn play() -> String {
    format!("play-{}", SCENARIOS.first().unwrap().id)
}

fn flags(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (bool, bool) {
    cx.read(|cx| {
        let app = shell.read(cx).app().read(cx);
        (app.home_open(), app.saves_open())
    })
}

/// Damages the stored session of one save.
fn spoil_session(folder: &Folder, id: &str) {
    let operate = fs::read_dir(folder.0.join(id))
        .unwrap()
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().starts_with("operate."))
        .unwrap();
    fs::write(operate.path(), "{}").unwrap();
}

/// Answers the engine's requests for the session as it is.
fn answer(fake: &Fake, cx: &mut VisualTestContext) {
    let id = fake
        .sent
        .borrow()
        .iter()
        .rev()
        .find_map(|message| match message {
            ToEngine::RequestSnapshot { id } => Some(*id),
            _ => None,
        });
    fake.say(FromEngine::Snapshot(snapshot()), cx);
    fake.say(
        FromEngine::CommandResult {
            id: id.unwrap(),
            result: CommandResult::done(),
        },
        cx,
    );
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
    let view = engine.view();
    assert_eq!(view.run, RunState::Running);
    FromEngine::View(view.into())
}

#[gpui_kit::test]
fn with_nothing_saved_a_scenario_is_played_from_the_first_screen(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    assert_eq!(said("welcome", cx), "Rail Ops Sim");
    assert!(!has("resume", cx));

    click("home-operate", cx);
    click(play(), cx);
    assert!(session(&shell, cx).is_some());
    assert!(!has("welcome", cx));
    assert_eq!(flags(&shell, cx), (false, false));

    click("home", cx);
    assert!(has("welcome", cx));
    keys("escape", cx);
    assert!(!has("welcome", cx));
    cx.dispatch_action(Run(Command::Home));
    frame(cx);
    assert!(has("welcome", cx));
}

#[gpui_kit::test]
fn every_scenario_can_be_played_from_its_card(cx: &mut TestAppContext) {
    start(cx);
    for scenario in SCENARIOS {
        let folder = Folder::new();
        let fake = Fake::default();
        let (shell, cx) = window(&folder.0, Some(&fake), cx);
        click("home-operate", cx);
        click(format!("play-{}", scenario.id), cx);
        assert!(session(&shell, cx).is_some(), "{}", scenario.name);
        assert!(!has("operate-screen", cx));
        assert!(!has("load-problem-text", cx));
    }
}

#[gpui_kit::test]
fn the_last_session_is_offered_and_resumed(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    let offered = said("resume-text", cx);
    assert!(
        offered.starts_with("Llandudno Junction \u{b7} Operating at "),
        "{offered}"
    );
    assert!(offered.contains(" \u{b7} saved "), "{offered}");

    click("resume", cx);
    assert!(session(&shell, cx).is_some());
    assert!(!has("welcome", cx));
    assert!(fake.sources.borrow()[0].snapshot.is_some());
    assert_eq!(
        cx.window_title().as_deref(),
        Some("Llandudno Junction \u{2014} rail-op-sim")
    );
    // why: resuming is not a change, and writes nothing.
    pass(cx);
    click("home", cx);
    assert!(!has("resume", cx));
}

#[gpui_kit::test]
fn closing_the_welcome_screen_resumes(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    keys("escape", cx);
    assert!(session(&shell, cx).is_some());
    assert!(fake.sources.borrow()[0].snapshot.is_some());
}

#[gpui_kit::test]
fn something_new_asks_before_it_replaces_the_work_on_offer(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);

    click("home-operate", cx);
    click(play(), cx);
    assert_eq!(said("replace-work", cx), "Operate Llandudno Junction?");
    assert!(said("lost Railway", cx).contains("track element"));
    assert!(said("lost Timetable", cx).ends_with("26 services"));
    assert!(said("lost Operating session", cx).contains("\u{2014} at "));
    keys("escape", cx);
    assert!(!has("replace-work", cx));
    assert!(session(&shell, cx).is_none());
    // why: turning it down leaves the player at the choice they came from.
    assert!(has("operate-screen", cx));
    keys("escape", cx);
    assert!(has("resume", cx));

    click("home-operate", cx);
    click(play(), cx);
    click("replace-confirm", cx);
    assert!(session(&shell, cx).is_some());
    assert!(fake.sources.borrow()[0].snapshot.is_none());
    pass(cx);
    let save = folder.store().read(AUTOSAVE_ID).unwrap();
    assert!(save.operate.is_none());
}

#[gpui_kit::test]
fn a_file_given_at_the_start_waits_for_the_autosave_and_asks(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    cx.update(|window, cx| {
        let app = shell.read(cx).app().clone();
        app.update(cx, |app, cx| app.set_home_open(false, cx));
        shell.update(cx, |shell, cx| {
            let scenario = SCENARIOS.first().unwrap();
            shell.open(
                Source::Scenario {
                    scenario,
                    timetable: scenario.default_timetable,
                },
                window,
                cx,
            );
        });
    });
    frame(cx);
    assert!(has("replace-work", cx));
    click("replace-cancel", cx);
    assert!(has("resume", cx));
}

#[gpui_kit::test]
fn a_lost_session_is_said_and_the_documents_still_open(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    spoil_session(&folder, AUTOSAVE_ID);
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    assert!(!said("resume-text", cx).contains(" at "));
    click("resume", cx);
    assert!(session(&shell, cx).is_some());
    assert_eq!(
        said("load-problem-text", cx),
        session_lost_message("Llandudno Junction")
    );
}

#[gpui_kit::test]
fn an_autosave_that_cannot_be_read_is_kept_and_said(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    fs::write(folder.0.join(AUTOSAVE_ID).join("details.json"), "{").unwrap();
    let (_, cx) = window(&folder.0, None, cx);
    assert!(!has("resume", cx));
    assert!(said("welcome-problem", cx).starts_with("Your last session could not be read."));
    let kept = fs::read_dir(&folder.0)
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().contains("unreadable"));
    assert!(kept);
}

#[gpui_kit::test]
fn the_players_own_files_are_picked_one_at_a_time(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    let files =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/llandudno-junction");
    let pick = |button: &'static str, path: PathBuf, cx: &mut VisualTestContext| {
        click(button, cx);
        cx.simulate_path_prompt_response(|_| Some(vec![path]));
        frame(cx);
    };
    click("home-operate", cx);
    pick("upload-railway", files.join("nothing.yaml"), cx);
    assert!(said("welcome-problem", cx).starts_with("nothing.yaml: "));
    pick("upload-railway", files.join("railway.yaml"), cx);
    pick(
        "upload-timetable",
        files.join("timetables/fri-0700-1100.yaml"),
        cx,
    );
    click("upload-operate", cx);
    assert!(session(&shell, cx).is_some());
}

fn save_as(name: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(name);
    keys("enter", cx);
}

#[gpui_kit::test]
fn saves_are_made_replaced_renamed_and_deleted(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("home-operate", cx);
    click(play(), cx);
    keys("secondary-s", cx);
    assert!(has("saves", cx));
    assert_eq!(said("no-saves", cx), "You have no saves yet.");

    keys("enter", cx);
    assert_eq!(said("save-problem", cx), "Enter a name for the save.");

    save_as("Monday", cx);
    assert_eq!(said("save-status", cx), "Working\u{2026}");
    answer(&fake, cx);
    assert_eq!(said("save-status", cx), "Saved \u{201c}Monday\u{201d}.");
    assert_eq!(said("Save Monday", cx), "Monday");
    let save = folder.store().named("monday").unwrap().unwrap();
    assert!(folder.store().read(&save.id).unwrap().operate.is_some());

    click("save-button", cx);
    assert_eq!(
        said("save-question", cx),
        "There is already a save called \u{201c}Monday\u{201d}."
    );
    // why: Escape backs out of the question before it closes the dialog.
    keys("escape", cx);
    assert!(!has("save-question", cx));
    assert!(has("saves", cx));
    click("save-button", cx);
    click("save-replace", cx);
    answer(&fake, cx);
    assert_eq!(
        folder
            .store()
            .list()
            .unwrap()
            .iter()
            .filter(|s| s.id != AUTOSAVE_ID)
            .count(),
        1
    );

    click("Rename Monday", cx);
    keys("secondary-a", cx);
    save_as("Friday", cx);
    assert_eq!(said("Save Friday", cx), "Friday");
    assert!(!has("Save Monday", cx));

    click("Delete Friday", cx);
    assert_eq!(said("save-question", cx), "Delete \u{201c}Friday\u{201d}?");
    click("save-cancel", cx);
    assert!(has("Save Friday", cx));
    click("Delete Friday", cx);
    click("save-delete", cx);
    assert_eq!(said("save-status", cx), "Deleted \u{201c}Friday\u{201d}.");
    assert!(has("no-saves", cx));

    keys("escape", cx);
    assert_eq!(flags(&shell, cx), (false, false));
}

#[gpui_kit::test]
fn a_damaged_save_is_shown_and_can_be_deleted(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, "good", "Good");
    write(&folder, "bad", "Bad");
    fs::write(folder.0.join("bad").join("details.json"), "{").unwrap();
    let (_, cx) = window(&folder.0, None, cx);
    click("home-saves", cx);
    assert_eq!(said("Save Good", cx), "Good");
    assert_eq!(
        said("damaged 1", cx),
        "This save cannot be opened. Part of it is missing or damaged."
    );
    click("Delete Damaged save 1", cx);
    click("save-delete", cx);
    assert!(!has("damaged 1", cx));
    assert!(!folder.0.join("bad").exists());
}

#[gpui_kit::test]
fn a_save_is_opened_after_the_questions_it_raises(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, "one", "Monday");
    spoil_session(&folder, "one");
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    click("home-operate", cx);
    click(play(), cx);
    fake.say(running_view(), cx);
    keys("secondary-s", cx);

    click("Open Monday", cx);
    assert_eq!(said("save-problem", cx), session_lost_message("Monday"));
    assert!(!has("replace-work", cx));
    click("Open Monday", cx);
    assert_eq!(said("replace-work", cx), "Open \u{201c}Monday\u{201d}?");
    click("replace-cancel", cx);
    assert!(has("saves", cx));
    assert_eq!(fake.sources.borrow().len(), 1);

    click("Open Monday", cx);
    click("replace-confirm", cx);
    assert_eq!(flags(&shell, cx), (false, false));
    assert_eq!(fake.sources.borrow().len(), 2);
    assert_eq!(fake.ended.get(), 1);
}

/// why: a railway takes the name of its file, and a long one once pushed the button out of the box.
#[gpui_kit::test]
fn a_long_name_leaves_the_resume_button_in_reach(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let documents = SavedDocuments {
        name: format!("{}.railway.yaml", "Llandudno Junction ".repeat(12)),
        ..documents()
    };
    folder
        .store()
        .write(AUTOSAVE_ID, AUTOSAVE_NAME, |_| {
            SaveContents::new(AppMode::Operate, false, Some(snapshot()), Some(documents))
        })
        .unwrap();
    let (shell, cx) = window(&folder.0, None, cx);
    click("resume", cx);
    assert!(session(&shell, cx).is_some());
}
