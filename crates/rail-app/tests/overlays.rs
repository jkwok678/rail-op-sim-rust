//! What lies over the map: warnings that hold the clock, the lights and the tooltips, and the beep.

#![cfg(test)]

mod operate_window;

use std::{
    cell::Cell as Counter,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AppContext as _, ElementId, Modifiers, TestAppContext, VisualTestContext, point, px,
    test::TestWindowExt as _,
};
use operate_window::{Window, click, frame, has, open, said, train, view};
use rail_app::{
    commands::{Command, Run},
    operate::Sound,
    panels::overlays::Layer,
    settings::Toggle,
    sound::{Beeper, LENGTH, wav},
};
use rail_core::{timetable::Cell, track::TrackKind};
use rail_session::messages::FromEngine;
use rail_sim::{
    disruptions::{FailureKind, RepairBand},
    types::{RunState, SimCommand, TrainStatus},
    view_types::{FailureView, SimView, TrainView, ViewSeg},
};

fn warn(window: &Window, texts: &[&str], cx: &mut VisualTestContext) {
    let lines = texts
        .iter()
        .map(|text| {
            serde_json::from_value(serde_json::json!(
                {"time": 0, "level": "warning", "text": text, "screen": text}
            ))
            .unwrap()
        })
        .collect();
    window.say(FromEngine::Log(lines), cx);
}

fn move_to(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    let id = id.into();
    frame(cx);
    let at = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_mouse_move(at, None, Modifiers::default());
    frame(cx);
}

fn move_away(cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(point(px(2.), px(400.)), None, Modifiers::default());
    frame(cx);
}

fn line(seq: u64) -> (&'static str, u64) {
    ("warning-line", seq)
}

#[gpui_kit::test]
fn the_pointer_on_a_warning_holds_the_clock(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    window.show(view(RunState::Running, Vec::new()), cx);
    warn(&window, &["First", "Second"], cx);
    assert_eq!(said(line(2), cx), "Second");
    let tops = cx
        .update(|window, _| [1u64, 2].map(|seq| window.find(("warning-line", seq)).bounds().top()));
    assert!(tops[1] < tops[0], "newest first");
    window.fake.take();

    move_to(line(2), cx);
    move_to(line(1), cx);
    assert_eq!(window.fake.take(), [SimCommand::Pause]);
    move_away(cx);
    assert_eq!(window.fake.take(), [SimCommand::Run]);
}

#[gpui_kit::test]
fn a_warning_is_removed_by_its_button_or_a_right_click(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    window.show(view(RunState::Running, Vec::new()), cx);
    warn(&window, &["First", "Second"], cx);
    window.fake.take();

    click(("warning-remove", 1u64), cx);
    assert!(!has(line(1), cx) && has(line(2), cx));
    assert_eq!(window.fake.take(), [SimCommand::Pause, SimCommand::Run]);

    move_away(cx);
    window.fake.take();
    let at = cx.update(|window, _| window.find(("warning-line", 2u64)).bounds().center());
    cx.simulate_mouse_down(at, gpui_kit::MouseButton::Right, Modifiers::default());
    frame(cx);
    assert!(!has(line(2), cx) && !has("warnings", cx));
    assert_eq!(window.fake.take(), []);
}

#[gpui_kit::test]
fn lines_that_go_from_under_the_pointer_let_the_clock_go(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    window.show(view(RunState::Running, Vec::new()), cx);
    warn(&window, &["Only"], cx);
    move_to(line(1), cx);
    window.fake.take();
    window.act(cx, |session| session.remove_warning(1));
    assert_eq!(window.fake.take(), [SimCommand::Run]);
}

#[gpui_kit::test]
fn a_clock_the_player_paused_stays_paused(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    window.show(view(RunState::Paused, Vec::new()), cx);
    warn(&window, &["Only"], cx);
    window.fake.take();
    move_to(line(1), cx);
    move_away(cx);
    assert_eq!(window.fake.take(), []);
}

fn crashed() -> TrainView {
    TrainView {
        status: TrainStatus::Crashed,
        ..train()
    }
}

/// A second layer on the same session, to be asked about the pulse.
fn layer(window: &Window, cx: &mut VisualTestContext) -> gpui_kit::Entity<Layer> {
    cx.update(|at, cx| {
        let app = window.shell.read(cx).app().clone();
        let map = window.shell.read(cx).map().clone();
        cx.new(|cx| Layer::new(window.session.clone(), map, app, at, cx))
    })
}

#[gpui_kit::test]
fn the_lights_flash_only_while_one_is_lit_and_the_clock_runs(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    let layer = layer(&window, cx);
    let flashing = |cx: &mut VisualTestContext| cx.read(|cx| layer.read(cx).flashing());
    window.show(view(RunState::Running, vec![train()]), cx);
    assert!(!has("attention-lights", cx) && !flashing(cx));

    window.show(view(RunState::Running, vec![crashed()]), cx);
    assert_eq!(said("Train crashed", cx), "Train crashed");
    assert!(flashing(cx));
    let frames = Rc::new(Counter::new(0));
    let counted = frames.clone();
    let _watch = cx.update(|_, cx| cx.observe(&layer, move |_, _| counted.set(counted.get() + 1)));
    for _ in 0..100 {
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert!((1..=4).contains(&frames.get()), "{}", frames.get());

    window.show(view(RunState::Paused, vec![crashed()]), cx);
    assert!(has("attention-lights", cx) && !flashing(cx));

    window.show(view(RunState::Running, vec![crashed()]), cx);
    click("flash-lights", cx);
    assert!(!flashing(cx));
    let flash = cx.read(|cx| {
        window
            .shell
            .read(cx)
            .app()
            .read(cx)
            .settings()
            .flash_warnings
    });
    assert!(!flash);
    click("flash-lights", cx);
    assert!(flashing(cx));
}

fn cell_of(window: &Window, kind: TrackKind, cx: &mut VisualTestContext) -> Cell {
    cx.read(|cx| {
        let map = window.shell.read(cx).map().read(cx);
        let (&(gx, gy), _) = map
            .scene()
            .tracks
            .iter()
            .find(|(_, track)| track.kind == kind)
            .unwrap();
        Cell { gx, gy }
    })
}

/// Puts the pointer on a cell brought to the middle of the map.
fn point_at(window: &Window, cell: Cell, cx: &mut VisualTestContext) {
    let map = cx.read(|cx| window.shell.read(cx).map().clone());
    cx.update(|_, cx| map.update(cx, |map, cx| map.centre_on(cell, cx)));
    frame(cx);
    let at = cx.read(|cx| {
        let map = map.read(cx);
        let at = map
            .camera()
            .grid_to_screen(f64::from(cell.gx), f64::from(cell.gy));
        map.bounds().origin + point(px(at.x as f32), px(at.y as f32))
    });
    cx.simulate_mouse_move(at, None, Modifiers::default());
    frame(cx);
}

fn toggle(toggle: Toggle, cx: &mut VisualTestContext) {
    cx.dispatch_action(Run(Command::Toggle(toggle)));
    frame(cx);
}

fn on(cell: Cell) -> TrainView {
    TrainView {
        segs: vec![ViewSeg {
            gx: cell.gx,
            gy: cell.gy,
            entry: 3,
            exit: 5,
            from: 0.0,
            to: 1.0,
        }],
        ..train()
    }
}

fn inside_the_map(id: &'static str, window: &Window, cx: &mut VisualTestContext) -> bool {
    frame(cx);
    let map = cx.read(|cx| window.shell.read(cx).map().read(cx).bounds());
    let tip = cx.update(|window, _| window.find(id).bounds());
    tip.left() >= map.left()
        && tip.right() <= map.right()
        && tip.top() >= map.top()
        && tip.bottom() <= map.bottom()
}

#[gpui_kit::test]
fn tooltips_come_and_go_with_what_is_under_the_pointer(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    window.show(view(RunState::Paused, Vec::new()), cx);
    let track = cell_of(&window, TrackKind::Straight, cx);
    point_at(&window, track, cx);
    assert!(!has("track-info-tooltip", cx), "the switch is off");

    toggle(Toggle::TrackInfo, cx);
    assert!(said("track-info-tooltip", cx).contains("km/h"));
    assert!(inside_the_map("track-info-tooltip", &window, cx));
    toggle(Toggle::TrainInfo, cx);

    // why: a train comes to a pointer that has not moved, and takes the track's place.
    window.show(view(RunState::Paused, vec![on(track)]), cx);
    assert!(said("train-info-tooltip", cx).starts_with("1A01"));
    assert!(!has("track-info-tooltip", cx));
    let noted = TrainView {
        reminder: Some("Hold".to_owned()),
        ..on(track)
    };
    window.show(view(RunState::Paused, vec![noted]), cx);
    assert!(said("train-info-tooltip", cx).contains("Note: Hold"));

    window.act(cx, |session| {
        session.open_train_menu(rail_sim::types::TrainId(1), 9.0, 9.0)
    });
    assert!(!has("train-info-tooltip", cx));
    window.act(cx, |session| session.close_train_menu());

    move_away(cx);
    assert!(!has("train-info-tooltip", cx) && !has("track-info-tooltip", cx));

    let exit = cell_of(&window, TrackKind::Exit, cx);
    point_at(&window, exit, cx);
    assert_eq!(
        said("exit-info-tooltip", cx),
        "Next train in\nNo more trains due"
    );
    assert!(!has("track-info-tooltip", cx));
}

fn failed_at(cell: Cell) -> SimView {
    let mut view = view(RunState::Paused, Vec::new());
    view.failures.push(FailureView {
        gx: cell.gx,
        gy: cell.gy,
        kind: FailureKind::Signal,
        repair: RepairBand::Unknown,
    });
    view
}

#[gpui_kit::test]
fn a_failure_is_told_above_the_pointer_whatever_the_switches_say(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    let cell = cell_of(&window, TrackKind::Straight, cx);
    window.show(failed_at(cell), cx);
    point_at(&window, cell, cx);
    assert_eq!(
        said("failure-info-tooltip", cx),
        "Signal failed. Repair time not yet known."
    );
    toggle(Toggle::TrackInfo, cx);
    let (above, below) = cx.update(|window, _| {
        (
            window.find("failure-info-tooltip").bounds(),
            window.find("track-info-tooltip").bounds(),
        )
    });
    assert!(above.bottom() < below.top());
    window.show(view(RunState::Paused, Vec::new()), cx);
    assert!(!has("failure-info-tooltip", cx));
}

#[gpui_kit::test]
fn a_tooltip_at_the_edge_stays_on_the_map(cx: &mut TestAppContext) {
    let (window, cx) = open(cx);
    window.show(view(RunState::Paused, Vec::new()), cx);
    toggle(Toggle::TrackInfo, cx);
    let cell = cell_of(&window, TrackKind::Straight, cx);
    let map = cx.read(|cx| window.shell.read(cx).map().clone());
    point_at(&window, cell, cx);
    // why: the map is moved until the cell is in its far corner, and the pointer goes after it.
    let corner = cx.update(|_, cx| {
        map.update(cx, |map, cx| {
            let bounds = map.bounds();
            let mut camera = map.camera();
            camera.pan_by(rail_app::camera::vec2(
                f64::from(f32::from(bounds.size.width)) / 2.0 - 6.0,
                -f64::from(f32::from(bounds.size.height)) / 2.0 + 60.0,
            ));
            map.set_camera(camera, cx);
            point(bounds.right() - px(6.), bounds.top() + px(60.))
        })
    });
    frame(cx);
    cx.simulate_mouse_move(corner, None, Modifiers::default());
    assert!(inside_the_map("track-info-tooltip", &window, cx));
}

#[test]
fn another_warning_while_it_beeps_adds_nothing() {
    let start = Instant::now();
    let later = Rc::new(Counter::new(Duration::ZERO));
    let plays = Rc::new(Counter::new(0));
    let (clock, counted) = (later.clone(), plays.clone());
    let beeper = Beeper::new(
        move || start + clock.get(),
        move || counted.set(counted.get() + 1),
    );
    beeper.beep();
    later.set(LENGTH - Duration::from_millis(1));
    beeper.beep();
    assert_eq!(plays.get(), 1);
    later.set(LENGTH);
    beeper.beep();
    assert_eq!(plays.get(), 2);
}

#[test]
fn the_sound_is_three_quiet_beeps() {
    let file = wav();
    assert_eq!(&file[..4], b"RIFF");
    assert_eq!(&file[36..40], b"data");
    let (pairs, _) = file[44..].as_chunks::<2>();
    let samples: Vec<i16> = pairs.iter().map(|&pair| i16::from_le_bytes(pair)).collect();
    // why: three of 200 ms with 50 ms after each, at 44100 samples a second.
    assert_eq!(samples.len(), 3 * 11_025);
    assert_eq!(LENGTH, Duration::from_millis(750));
    let loudest = samples.iter().map(|sample| sample.unsigned_abs()).max();
    assert!((4_800..=4_915).contains(&loudest.unwrap()), "{loudest:?}");
    assert_eq!(samples[0], 0);
    assert!(samples[8_820..11_025].iter().all(|&sample| sample == 0));
}
