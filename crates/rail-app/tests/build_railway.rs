//! The whole path a player takes: build or change a railway, keep it, operate it, leave, and
//! come back to it.

#![cfg(test)]

mod common;

use std::{fs, sync::Arc, time::Duration};

use common::*;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};
use rail_app::{
    camera::{CELL_SIZE, vec2},
    commands::{Command, Run},
    shell::Shell,
};
use rail_core::{
    map::RailMap,
    timetable::{Cell, Timetable},
    track::{SignalAspect, Subtype, TrackKind},
};
use rail_editor::{
    Editor,
    pieces::Piece,
    tools::{section::SectionEdit, select::ElementEdit},
};
use rail_session::{
    documents::{SCENARIOS, open_timetable},
    saves::{AUTOSAVE_ID, AppMode},
    shortcuts::ShortcutId,
};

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

/// Waits for work done on other threads: the engine, and reading and writing files.
#[track_caller]
fn wait(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    cx.executor().allow_parking();
    for _ in 0..1500 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("it never happened");
}

#[track_caller]
fn wait_for_view(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    wait(cx, |cx| {
        session(shell, cx).is_some_and(|session| cx.read(|cx| session.read(cx).view.is_some()))
    });
}

#[gpui_kit::test]
fn closing_the_welcome_screen_brings_the_railway_back_before_the_next_edit(
    cx: &mut TestAppContext,
) {
    start(cx);
    for close in ["escape", "home-close"] {
        let folder = Folder::new();
        {
            let (shell, cx) = window(&folder.0, None, cx);
            click("home-new", cx);
            keys("2", cx);
            choose_straight(&shell, cx);
            for gx in 0..3 {
                click_cell(&shell, gx, 0, cx);
            }
            assert_eq!(elements(&shell, cx), 3);
            pass(cx);
        }
        let (shell, cx) = window(&folder.0, None, cx);
        assert!(has("resume", cx));
        match close {
            "escape" => keys("escape", cx),
            button => click(button, cx),
        }
        assert!(!has("welcome", cx));
        assert_eq!(elements(&shell, cx), 3, "{close}");

        keys("2", cx);
        choose_straight(&shell, cx);
        click_cell(&shell, 3, 0, cx);
        pass(cx);
        let save = folder.store().read(AUTOSAVE_ID).unwrap();
        assert_eq!(save.documents.railway.tracks().count(), 4, "{close}");
    }
}

#[gpui_kit::test]
fn an_edited_railway_is_saved_operated_closed_and_resumed(cx: &mut TestAppContext) {
    start(cx);
    cx.executor().allow_parking();
    let folder = Folder::new();
    let mut again = cx.clone();
    let (shell, cx) = window(&folder.0, None, cx);
    click("home-operate", cx);
    click(format!("play-{}", SCENARIOS.first().unwrap().id), cx);
    wait_for_view(&shell, cx);

    // Change the speed of a track.
    click("mode-railway", cx);
    if has("replace-confirm", cx) {
        click("replace-confirm", cx);
    }
    assert_eq!(mode(&shell, cx), AppMode::Railway);
    let (gx, gy) = editor(&shell, cx, |editor| {
        let map = editor.map();
        map.tracks()
            .next()
            .map(|(_, track)| (track.x, track.y))
            .unwrap()
    });
    let speed = |map: &RailMap| map.track_at(gx, gy).unwrap().main_speed;
    assert_ne!(editor(&shell, cx, |editor| speed(editor.map())), 77.0);
    cx.update(|_, cx| {
        let editor = shell.read(cx).app().read(cx).editor().clone();
        editor.update(cx, |editor, cx| {
            editor.selected_element = Some(Cell { gx, gy });
            editor.apply_element_edit(ElementEdit {
                speed_and_length: Some(SectionEdit {
                    main_speed: 77.0,
                    main_length: 123.0,
                    secondary_speed: None,
                    secondary_length: None,
                }),
                name: None,
                aspect: None,
            });
            cx.notify();
        });
    });
    frame(cx);

    // Save it to a file.
    let path = folder.0.join("edited.railway.yaml");
    cx.dispatch_action(Run(Command::SaveRailwayAs));
    frame(cx);
    let chosen = path.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    wait(cx, |_| {
        fs::read_to_string(&path)
            .is_ok_and(|text| RailMap::from_yaml(&text).is_ok_and(|map| speed(&map) == 77.0))
    });

    // Operate it until a train has come.
    keys("o", cx);
    assert_eq!(mode(&shell, cx), AppMode::Operate);
    wait_for_view(&shell, cx);
    let running = session(&shell, cx).unwrap();
    keys("p", cx);
    wait(cx, |cx| {
        cx.read(|cx| {
            let snapshot = running.read(cx).snapshot.as_ref();
            snapshot.is_some_and(|snapshot| !snapshot.state.trains.is_empty())
        })
    });
    assert!(cx.read(|cx| {
        let app = shell.read(cx).app().read(cx);
        Arc::ptr_eq(&app.railway().unwrap().map, app.editor().read(cx).map())
    }));

    // Close the window. The autosave keeps the edit and the session.
    // why: a window saves as it is let go of, so the test must not hold on to it.
    drop(running);
    drop(shell);
    cx.update(|window, _| window.remove_window());
    wait(cx, |_| {
        folder.store().read(AUTOSAVE_ID).is_ok_and(|save| {
            save.operate
                .is_some_and(|kept| !kept.state.trains.is_empty())
        })
    });
    let stored = folder.store().read(AUTOSAVE_ID).unwrap();
    assert_eq!(speed(&stored.documents.railway), 77.0);
    let time = stored.operate.as_ref().unwrap().state.time;

    // Come back to it.
    let (shell, cx) = window(&folder.0, None, &mut again);
    wait(cx, |cx| {
        frame(cx);
        has("resume", cx)
    });
    click("resume", cx);
    wait_for_view(&shell, cx);
    let resumed = session(&shell, cx).unwrap();
    let (now, trains) = cx.read(|cx| {
        let view = resumed.read(cx).view.as_ref().unwrap();
        (view.time, view.trains.len())
    });
    assert_eq!(now, time);
    assert!(trains > 0);
    assert_eq!(editor(&shell, cx, |editor| speed(editor.map())), 77.0);
}

#[gpui_kit::test]
fn an_edited_timetable_is_saved_operated_closed_and_resumed(cx: &mut TestAppContext) {
    start(cx);
    cx.executor().allow_parking();
    let folder = Folder::new();
    let mut again = cx.clone();
    let (shell, cx) = window(&folder.0, None, cx);
    click("home-operate", cx);
    click(format!("play-{}", SCENARIOS.first().unwrap().id), cx);
    wait_for_view(&shell, cx);
    click("mode-timetable", cx);
    if has("replace-confirm", cx) {
        click("replace-confirm", cx);
    }
    assert_eq!(mode(&shell, cx), AppMode::Timetable);

    // Type into the first service, and save the timetable to a file.
    click("description", cx);
    cx.simulate_keystrokes("end");
    cx.simulate_input(" (edited)");
    cx.update(|window, cx| window.blur(cx));
    frame(cx);
    let edited = |timetable: &Timetable| {
        let first = timetable.services.first().unwrap();
        first
            .description
            .as_ref()
            .is_some_and(|text| text.ends_with(" (edited)"))
    };
    let path = folder.0.join("edited.timetable.yaml");
    cx.dispatch_action(Run(Command::Key(ShortcutId::Save)));
    frame(cx);
    let chosen = path.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    wait(cx, |_| {
        open_timetable(&path).is_ok_and(|file| edited(&file.timetable))
    });

    // Operate it until a train has come.
    keys("o", cx);
    assert_eq!(mode(&shell, cx), AppMode::Operate);
    wait_for_view(&shell, cx);
    let running = session(&shell, cx).unwrap();
    assert!(cx.read(|cx| edited(&running.read(cx).source().timetable)));
    keys("p", cx);
    wait(cx, |cx| {
        cx.read(|cx| {
            let snapshot = running.read(cx).snapshot.as_ref();
            snapshot.is_some_and(|snapshot| !snapshot.state.trains.is_empty())
        })
    });

    // why: a window saves as it is let go of, so the test must not hold on to it.
    drop(running);
    drop(shell);
    cx.update(|window, _| window.remove_window());
    wait(cx, |_| {
        folder.store().read(AUTOSAVE_ID).is_ok_and(|save| {
            save.operate
                .is_some_and(|kept| !kept.state.trains.is_empty())
        })
    });
    let stored = folder.store().read(AUTOSAVE_ID).unwrap();
    assert!(edited(&stored.documents.timetable));

    let (shell, cx) = window(&folder.0, None, &mut again);
    wait(cx, |cx| {
        frame(cx);
        has("resume", cx)
    });
    click("resume", cx);
    wait_for_view(&shell, cx);
    let resumed = session(&shell, cx).unwrap();
    assert!(cx.read(|cx| {
        let session = resumed.read(cx);
        let view = session.view.as_ref().unwrap();
        edited(&session.source().timetable)
            && view.time == stored.operate.as_ref().unwrap().state.time
            && !view.trains.is_empty()
    }));
}
