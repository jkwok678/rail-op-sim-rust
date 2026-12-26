//! The autosave: when it is written, what survives a closed window, and two windows on one folder.

#![cfg(test)]

mod common;

use std::{fs, time::Duration};

use common::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use rail_app::{
    commands::{Command, Run},
    railway::Source,
    shell::Shell,
};
use rail_session::{
    documents::SCENARIOS,
    messages::FromEngine,
    saves::{AUTOSAVE_ID, AUTOSAVE_NAME, OpenedSave},
    session::Session,
};
use rail_sim::types::RunState;

fn play(cx: &mut VisualTestContext) {
    click("home-operate", cx);
    click(format!("play-{}", SCENARIOS.first().unwrap().id), cx);
}

fn saved(folder: &Folder) -> Option<OpenedSave> {
    folder.store().read(AUTOSAVE_ID).ok()
}

fn saved_time(folder: &Folder) -> Option<f64> {
    saved(folder)?.operate.map(|snapshot| snapshot.state.time)
}

fn close(shell: Entity<Shell>, cx: &mut VisualTestContext) {
    drop(shell);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_change_is_written_a_second_later(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (_, cx) = window(&folder.0, Some(&fake), cx);
    pass(cx);
    assert!(!folder.0.join(AUTOSAVE_ID).exists(), "nothing was open");

    play(cx);
    assert!(saved(&folder).is_none());
    pass(cx);
    let save = saved(&folder).unwrap();
    assert!(save.operate.is_none());
    assert_eq!(save.documents.name, "Llandudno Junction");

    let snapshot = snapshot();
    fake.say(FromEngine::Snapshot(snapshot.clone()), cx);
    assert_eq!(saved_time(&folder), None);
    pass(cx);
    assert_eq!(saved_time(&folder), Some(snapshot.state.time));
}

#[gpui_kit::test]
fn an_app_left_untouched_keeps_the_session_on_offer(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    write(&folder, AUTOSAVE_ID, AUTOSAVE_NAME);
    let details = folder.0.join(AUTOSAVE_ID).join("details.json");
    let before = fs::read(&details).unwrap();
    let (shell, cx) = window(&folder.0, None, cx);
    pass(cx);
    close(shell, cx);
    assert_eq!(fs::read(&details).unwrap(), before);
}

#[gpui_kit::test]
fn closing_the_window_writes_what_is_waiting(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    play(cx);
    fake.say(FromEngine::Snapshot(snapshot()), cx);
    assert!(saved(&folder).is_none());
    close(shell, cx);
    assert!(saved_time(&folder).is_some());
    assert_eq!(fake.ended.get(), 1);
}

#[gpui_kit::test]
fn quitting_writes_what_is_waiting(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (_, cx) = window(&folder.0, Some(&fake), cx);
    play(cx);
    fake.say(FromEngine::Snapshot(snapshot()), cx);
    cx.cx.update(|cx| cx.shutdown());
    assert!(saved_time(&folder).is_some());
}

#[gpui_kit::test]
fn a_failed_write_is_told_once(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    // why: a file where the folder should be, so nothing can be written.
    fs::write(&folder.0, "").unwrap();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    play(cx);
    pass(cx);
    let problem =
        |cx: &mut VisualTestContext| cx.read(|cx| shell.read(cx).problem(cx).map(str::to_owned));
    let told = problem(cx).unwrap();
    assert!(
        told.starts_with("Autosave failed. Nothing was saved."),
        "{told}"
    );
    cx.update(|_, cx| {
        let app = shell.read(cx).app().clone();
        app.update(cx, |app, cx| app.set_problem(None, cx));
    });
    fake.say(FromEngine::Snapshot(snapshot()), cx);
    pass(cx);
    assert_eq!(problem(cx), None);
}

#[gpui_kit::test]
fn two_windows_on_one_folder_leave_a_whole_save(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let (first, second) = (Fake::default(), Fake::default());
    let mut other = cx.clone();
    let (_, a) = window(&folder.0, Some(&first), cx);
    let (other_shell, b) = window(&folder.0, Some(&second), &mut other);
    let services = |folder: &Folder| {
        let save = saved(folder).unwrap();
        assert!(save.operate.is_some());
        save.documents.timetable.services.len()
    };
    play(a);
    first.say(FromEngine::Snapshot(snapshot()), a);
    pass(a);
    assert_eq!(services(&folder), 26);

    let app = b.read(|cx| other_shell.read(cx).app().clone());
    b.update(|_, cx| {
        app.update(cx, |app, cx| {
            let scenario = SCENARIOS.first().unwrap();
            app.open(
                Source::Scenario {
                    scenario,
                    timetable: "0600",
                },
                cx,
            );
        });
    });
    frame(b);
    second.say(FromEngine::Snapshot(snapshot()), b);
    pass(b);
    assert_eq!(services(&folder), 96);

    // why: the first finds the other's stamp, so it writes its own documents with its session.
    first.say(FromEngine::Snapshot(snapshot()), a);
    pass(a);
    assert_eq!(services(&folder), 26);
}

#[gpui_kit::test]
fn a_stopped_session_keeps_its_last_state_and_offers_it(cx: &mut TestAppContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    play(cx);
    let snapshot = snapshot();
    fake.say(FromEngine::Snapshot(snapshot.clone()), cx);
    fake.say(FromEngine::Error("The boiler burst.".to_owned()), cx);
    pass(cx);
    assert_eq!(saved_time(&folder), Some(snapshot.state.time));

    cx.dispatch_action(Run(Command::Home));
    frame(cx);
    click("resume", cx);
    assert_eq!(fake.sources.borrow().len(), 2);
    assert!(fake.sources.borrow()[1].snapshot.is_some());
    assert!(session(&shell, cx).is_some());
}

/// Waits for an engine on its own thread.
fn wait(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    cx.executor().allow_parking();
    for _ in 0..1000 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the engine did not get there");
}

fn look<T>(
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&Session) -> T,
) -> T {
    cx.read(|cx| read(session.read(cx)))
}

#[gpui_kit::test]
fn a_session_played_and_closed_is_resumed_as_it_was(cx: &mut TestAppContext) {
    start(cx);
    cx.executor().allow_parking();
    let folder = Folder::new();
    let mut again = cx.clone();
    let (shell, cx) = window(&folder.0, None, cx);
    play(cx);
    let session_one = session(&shell, cx).unwrap();
    wait(cx, |cx| look(&session_one, cx, |s| s.view.is_some()));
    cx.simulate_keystrokes("p");
    cx.update(|_, cx| {
        session_one.update(cx, |session, _| session.jump_clock(30.0));
    });
    wait(cx, |cx| {
        look(&session_one, cx, |s| {
            s.snapshot
                .as_ref()
                .is_some_and(|snapshot| !snapshot.state.trains.is_empty())
        })
    });
    drop(session_one);
    close(shell, cx);
    cx.run_until_parked();
    let stored = saved(&folder).unwrap().operate.unwrap();
    assert!(!stored.state.trains.is_empty());

    let (shell, cx) = window(&folder.0, None, &mut again);
    wait(cx, |cx| {
        frame(cx);
        has("resume", cx)
    });
    click("resume", cx);
    wait(cx, |cx| session(&shell, cx).is_some());
    let resumed = session(&shell, cx).unwrap();
    wait(cx, |cx| {
        look(&resumed, cx, |s| s.view.is_some() && !s.log.is_empty())
    });
    let (time, run, trains, log) = look(&resumed, cx, |s| {
        let view = s.view.as_ref().unwrap();
        (
            view.time,
            view.run,
            view.trains.iter().map(|train| train.id).collect::<Vec<_>>(),
            s.log.iter().map(|l| l.line.clone()).collect::<Vec<_>>(),
        )
    });
    assert_ne!(run, RunState::Running);
    assert_eq!(time, stored.state.time);
    assert_eq!(
        trains,
        stored
            .state
            .trains
            .iter()
            .map(|train| train.id)
            .collect::<Vec<_>>()
    );
    assert_eq!(log, stored.log);
}
