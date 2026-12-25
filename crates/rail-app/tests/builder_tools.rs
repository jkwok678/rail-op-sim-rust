//! The toolbar, the palette and the area panel, used as a person uses them.

#![cfg(test)]

mod common;

use common::*;
use gpui_kit::{
    Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
    point, px, test::TestWindowExt as _,
};
use rail_app::{camera::Camera, shell::Shell};
use rail_core::{
    map::RailMap,
    track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_editor::{
    Editor,
    pieces::Piece,
    tools::{Tool, direction::DirectionMode},
};

fn open(cx: &mut TestAppContext) -> (Folder, Entity<Shell>, &mut VisualTestContext) {
    start(cx);
    let folder = Folder::new();
    let (shell, cx) = window(&folder.0, None, cx);
    cx.update(|_, cx| {
        let app = shell.read(cx).app().clone();
        app.update(cx, |app, cx| app.set_home_open(false, cx));
    });
    frame(cx);
    // why: cell (0, 0) in the middle of the map, a cell 32 points wide.
    cx.update(|_, cx| {
        let map = shell.read(cx).map().clone();
        map.update(cx, |map, cx| {
            let size = map.bounds().size;
            let pan = rail_app::camera::vec2(
                f64::from(f32::from(size.width)) / 2.0,
                f64::from(f32::from(size.height)) / 2.0,
            );
            map.set_camera(Camera::new(1.0, pan), cx);
        });
    });
    frame(cx);
    (folder, shell, cx)
}

fn read<R>(shell: &Entity<Shell>, cx: &mut VisualTestContext, ask: impl FnOnce(&Editor) -> R) -> R {
    cx.read(|cx| ask(shell.read(cx).app().read(cx).editor().read(cx)))
}

fn edit(shell: &Entity<Shell>, cx: &mut VisualTestContext, act: impl FnOnce(&mut Editor)) {
    cx.update(|_, cx| {
        let editor = shell.read(cx).app().read(cx).editor().clone();
        editor.update(cx, |editor, cx| {
            act(editor);
            cx.notify();
        });
    });
    frame(cx);
}

fn straight(name: &str) -> Subtype {
    Subtype::of_kind(TrackKind::Straight)
        .into_iter()
        .find(|subtype| subtype.as_str() == name)
        .unwrap()
}

/// A line of three along y = 0, each end open.
fn lay_line(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for x in 0..3 {
        let data = TrackData::with_options(straight("STRAIGHTH"), TrackDataOptions::default());
        map.add_track(data, x, 0).unwrap();
    }
    edit(shell, cx, |editor| editor.load(std::sync::Arc::new(map)));
}

/// A line closed by a buffer at each end.
fn lay_joined_line(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let buffer = |name: &str| {
        Subtype::of_kind(TrackKind::Buffer)
            .into_iter()
            .find(|subtype| subtype.as_str() == name)
            .unwrap()
    };
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for (x, subtype) in [
        (0, buffer("BUFFERLEFT")),
        (1, straight("STRAIGHTH")),
        (2, buffer("BUFFERRIGHT")),
    ] {
        map.add_track(
            TrackData::with_options(subtype, TrackDataOptions::default()),
            x,
            0,
        )
        .unwrap();
    }
    edit(shell, cx, |editor| editor.load(std::sync::Arc::new(map)));
    assert!(read(shell, cx, |e| e.report().connected));
}

fn spot(shell: &Entity<Shell>, gx: f64, gy: f64, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.read(|cx| {
        let map = shell.read(cx).map().read(cx);
        let at = map.camera().grid_to_screen(gx, gy);
        map.bounds().origin + point(px(at.x as f32), px(at.y as f32))
    })
}

fn click_cell(shell: &Entity<Shell>, gx: i32, gy: i32, cx: &mut VisualTestContext) {
    let at = spot(shell, f64::from(gx), f64::from(gy), cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    frame(cx);
}

fn drag_cells(shell: &Entity<Shell>, from: (i32, i32), to: (i32, i32), cx: &mut VisualTestContext) {
    let a = spot(shell, f64::from(from.0), f64::from(from.1), cx);
    let b = spot(shell, f64::from(to.0), f64::from(to.1), cx);
    cx.simulate_mouse_move(a, None, Modifiers::default());
    cx.simulate_mouse_down(a, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(b, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::default());
    frame(cx);
}

fn label(id: &str, cx: &mut VisualTestContext) -> String {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

fn tooltip(id: &'static str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.find(id).description().unwrap_or_default().to_owned())
}

fn disabled(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.find(id).disabled() == Some(true))
}

fn bounds(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, _| window.find(id).bounds())
}

fn type_in(id: &'static str, text: &str, cx: &mut VisualTestContext) {
    click(id, cx);
    cx.update(|window, cx| window.input(text, cx));
    frame(cx);
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    frame(cx);
}

fn total(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    read(shell, cx, |e| e.map().tracks().count())
}

fn values_at(shell: &Entity<Shell>, x: i32, cx: &mut VisualTestContext) -> (f64, f64) {
    read(shell, cx, |e| {
        let id = e.map().track_id_at(x, 0).unwrap();
        let track = e.map().track(id).unwrap();
        (track.main_speed, track.main_length)
    })
}

#[gpui_kit::test]
fn a_piece_is_chosen_placed_and_undone(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    assert!(!has("palette", cx));
    assert!(disabled("undo", cx) && disabled("redo", cx));
    assert_eq!(tooltip("undo", cx), "Nothing to undo");

    click("tool-add", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);
    assert!(has("palette", cx));
    assert_eq!(label("piece-title", cx), "Add");
    click("kind-Straight", cx);
    assert_eq!(label("piece-title", cx), "Straight");
    click("piece-STRAIGHTH", cx);
    assert!(matches!(
        read(&shell, cx, |e| e.piece),
        Some(Piece::Track(subtype, _)) if subtype.as_str() == "STRAIGHTH"
    ));
    for x in 0..3 {
        click_cell(&shell, x, 0, cx);
    }
    assert_eq!(total(&shell, cx), 3);
    assert!(tooltip("undo", cx).starts_with("Undo add straight track ("));
    click("undo", cx);
    assert_eq!(total(&shell, cx), 2);
    assert!(tooltip("redo", cx).starts_with("Redo add straight track ("));
    click("redo", cx);
    assert_eq!(total(&shell, cx), 3);

    click("piece-back", cx);
    assert_eq!(label("piece-title", cx), "Add");
    click("piece-close", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Select);
    assert!(!has("palette", cx));
    // why: the keys still work once the list has gone.
    keys("2", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);
}

#[gpui_kit::test]
fn a_signal_takes_the_aspect_and_an_element_with_one_piece_is_armed_at_once(
    cx: &mut TestAppContext,
) {
    let (_folder, shell, cx) = open(cx);
    click("tool-add", cx);
    click("kind-Signal", cx);
    assert_eq!(label("piece-SIGNALLEFT", cx), "SIGNALLEFT (4-aspect)");
    click("aspect-2", cx);
    assert_eq!(label("piece-SIGNALRIGHT", cx), "SIGNALRIGHT (2-aspect)");
    click("aspect-1", cx);
    assert_eq!(label("piece-SIGNALRIGHT", cx), "SIGNALRIGHT (Shunt)");
    click("piece-SIGNALUP", cx);
    assert!(matches!(
        read(&shell, cx, |e| e.piece),
        Some(Piece::Track(_, SignalAspect::Shunt))
    ));

    click("piece-back", cx);
    click("kind-Level Crossing", cx);
    assert_eq!(read(&shell, cx, |e| e.piece), Some(Piece::LevelCrossing));
    assert_eq!(label("piece-title", cx), "Level Crossing");
    assert!(has("piece-hint", cx));
    assert!(!has("piece-LEVELCROSSING", cx));
}

#[gpui_kit::test]
fn every_heading_opens_its_pieces(cx: &mut TestAppContext) {
    let (_folder, _shell, cx) = open(cx);
    click("tool-add", cx);
    for (heading, piece) in [
        ("Curved", "TIGHTCURVE1"),
        ("Switch", "SWITCH16"),
        ("Buffer", "BUFFERLEFT"),
        ("Exit", "EXITUP"),
        ("Directed", "DIRECTEDLEFT"),
        ("Crossover", "CROSSOVER6"),
        ("Flyover", "FLYOVER12"),
        ("Linked", "LINKUP"),
        ("Bridge / Underpass", "BRIDGE1"),
        ("Parapet", "PARAPET28"),
        ("Platform", "PLATFORM_DOWN_SET"),
    ] {
        let id = gpui_kit::SharedString::from(format!("kind-{heading}"));
        click(id, cx);
        assert!(has(format!("piece-{piece}"), cx), "{heading}");
        click("piece-back", cx);
    }
}

#[gpui_kit::test]
fn the_direction_tool_says_why_it_is_off_and_brings_erasing_with_it(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    assert!(disabled("tool-direction", cx));
    assert_eq!(
        tooltip("tool-direction", cx),
        "Set direction \u{2014} place some track first"
    );
    lay_line(&shell, cx);
    assert!(tooltip("tool-direction", cx).contains("open end"));
    click("tool-direction", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Select);

    lay_joined_line(&shell, cx);
    assert!(!disabled("tool-direction", cx));
    assert!(!has("erase-directions", cx));
    click("tool-direction", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Direction);
    click("erase-directions", cx);
    assert_eq!(read(&shell, cx, |e| e.direction.mode), DirectionMode::Erase);
    assert!(tooltip("erase-directions", cx).starts_with("Erasing directions"));
    click("erase-directions", cx);
    assert_eq!(read(&shell, cx, |e| e.direction.mode), DirectionMode::Set);
    click("tool-select", cx);
    assert!(!has("erase-directions", cx));
}

#[gpui_kit::test]
fn the_switches_show_links_and_arrows(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    assert_eq!(label("link-highlights", cx), "Show link highlights");
    click("link-highlights", cx);
    assert!(read(&shell, cx, |e| e.show_link_highlights));
    assert_eq!(label("link-highlights", cx), "Hide link highlights");
    click("direction-arrows", cx);
    assert!(read(&shell, cx, |e| e.show_directions));
    assert!(cx.read(|cx| { shell.read(cx).app().read(cx).settings().show_directions }));
}

#[gpui_kit::test]
fn the_toolbar_is_dragged_with_the_palette_and_cannot_be_lost(cx: &mut TestAppContext) {
    let (_folder, _shell, cx) = open(cx);
    click("tool-add", cx);
    let bar = bounds("builder-toolbar", cx);
    let palette = bounds("palette", cx);
    assert_eq!(palette.origin, bar.origin + point(px(56.), px(0.)));

    let drag = |by: Point<Pixels>, cx: &mut VisualTestContext| {
        let handle = bounds("toolbar-handle", cx).center();
        cx.simulate_mouse_move(handle, None, Modifiers::default());
        cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            handle + point(px(8.), px(8.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        frame(cx);
        cx.simulate_mouse_move(handle + by, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(handle + by, MouseButton::Left, Modifiers::default());
        frame(cx);
    };
    drag(point(px(300.), px(100.)), cx);
    let moved = bounds("builder-toolbar", cx);
    assert_eq!(moved.origin, bar.origin + point(px(300.), px(100.)));
    assert_eq!(
        bounds("palette", cx).origin,
        moved.origin + point(px(56.), px(0.))
    );

    drag(point(px(-5000.), px(-5000.)), cx);
    assert_eq!(bounds("builder-toolbar", cx).origin, point(px(0.), px(0.)));
    drag(point(px(5000.), px(5000.)), cx);
    let far = bounds("builder-toolbar", cx).origin;
    let view = cx.update(|window, _| window.viewport_size());
    assert!(far.x <= view.width - px(40.) && far.y <= view.height - px(40.));
    // why: what was dragged off can still be taken by its handle.
    drag(point(px(-400.), px(-300.)), cx);
    assert_eq!(
        bounds("builder-toolbar", cx).origin,
        far - point(px(400.), px(300.))
    );
}

#[gpui_kit::test]
fn an_area_is_measured_and_given_speeds_and_lengths(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    lay_line(&shell, cx);
    assert!(!has("area-panel", cx));
    drag_cells(&shell, (-1, -1), (3, 1), cx);
    assert_eq!(label("area-panel", cx), "Selected area");
    assert_eq!(label("area-size", cx), "5 \u{d7} 3 cells");
    assert_eq!(label("area-count", cx), "3 track pieces");

    // why: two blanks change nothing and leave no step.
    click("area-apply", cx);
    assert!(!has("area-refused", cx));
    assert!(read(&shell, cx, |e| e.history().undo_label().is_none()));

    type_in("area-speed", "80", cx);
    for bad in ["0", "-5", "5e", "Infinity"] {
        type_in("area-length", bad, cx);
        click("area-apply", cx);
        assert!(has("area-refused", cx), "{bad}");
        assert_eq!(label("area-length", cx), "Length per track (m), refused");
        assert_eq!(label("area-speed", cx), "Speed (km/h)");
        assert_eq!(values_at(&shell, 1, cx), (200.0, 100.0));
        click("area-length", cx);
        keys("cmd-a backspace", cx);
    }
    type_in("area-length", "250", cx);
    // why: Enter applies, as the button does.
    keys("enter", cx);
    assert!(!has("area-refused", cx));
    for x in 0..3 {
        assert_eq!(values_at(&shell, x, cx), (80.0, 250.0));
    }
    click("undo", cx);
    assert_eq!(values_at(&shell, 1, cx), (200.0, 100.0));

    // why: numbers typed for one area do not carry to the next.
    drag_cells(&shell, (-1, -1), (3, 1), cx);
    type_in("area-speed", "80", cx);
    drag_cells(&shell, (-1, -1), (1, 1), cx);
    click("area-apply", cx);
    assert_eq!(values_at(&shell, 0, cx), (200.0, 100.0));
}

#[gpui_kit::test]
fn an_area_is_filled_turned_moved_copied_and_deleted(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    lay_line(&shell, cx);
    drag_cells(&shell, (0, 0), (2, 1), cx);

    click("area-fill", cx);
    assert_eq!(label("piece-title", cx), "Fill with");
    assert!(!has("kind-Level Crossing", cx));
    assert!(!has("area-apply", cx));
    click("kind-Concourse", cx);
    assert!(!has("area-no-room", cx));
    click("kind-Concourse", cx);
    assert!(has("area-no-room", cx));
    click("kind-Straight", cx);
    click("piece-STRAIGHTV", cx);
    click("piece-close", cx);
    assert!(!has("piece-title", cx) && has("area-apply", cx));
    click("undo", cx);
    click("undo", cx);

    drag_cells(&shell, (0, 0), (2, 1), cx);
    click("area-fill", cx);
    click("kind-Signal", cx);
    click("aspect-1", cx);
    click("piece-SIGNALUP", cx);
    let aspect = read(&shell, cx, |e| {
        let id = e.map().track_id_at(1, 1).unwrap();
        e.map().track(id).unwrap().aspect()
    });
    assert_eq!(aspect, Some(SignalAspect::Shunt.value()));
    assert_eq!(total(&shell, cx), 6);
    click("undo", cx);

    drag_cells(&shell, (0, 0), (2, 0), cx);
    click("turn-mirror", cx);
    assert_eq!(
        read(&shell, cx, |e| e.history().undo_label().map(str::to_owned)),
        Some("Turn area".to_owned())
    );
    assert_eq!(label("area-panel", cx), "Selected area");

    // why: not square, so a quarter turn picks it up.
    click("turn-right", cx);
    assert_eq!(label("area-panel", cx), "Moving an area");
    assert_eq!(label("area-size", cx), "1 \u{d7} 3 cells");
    assert_eq!(label("area-replaced", cx), "0 pieces will be replaced");
    click("turn-left", cx);
    assert_eq!(label("area-size", cx), "3 \u{d7} 1 cells");
    click("turn-left", cx);
    click_cell(&shell, 6, 3, cx);
    assert!(read(&shell, cx, |e| e.held.is_none()));
    assert!(read(&shell, cx, |e| e.map().track_id_at(1, 0).is_none()));
    assert!(read(&shell, cx, |e| e.map().track_id_at(6, 3).is_some()));
    click("undo", cx);

    drag_cells(&shell, (0, 0), (2, 0), cx);
    click("area-copy", cx);
    assert_eq!(label("area-panel", cx), "Placing a copy");
    assert_eq!(label("area-replaced", cx), "3 pieces will be replaced");
    assert!(!has("area-cut", cx));
    keys("escape", cx);
    assert_eq!(label("area-panel", cx), "Selected area");
    click("area-cut", cx);
    assert_eq!(label("area-panel", cx), "Moving an area");
    keys("escape", cx);
    click("area-delete", cx);
    assert_eq!(total(&shell, cx), 0);
    assert!(!has("area-panel", cx));
}

#[gpui_kit::test]
fn both_directions_wait_for_a_joined_railway(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    lay_line(&shell, cx);
    drag_cells(&shell, (-1, -1), (3, 1), cx);
    assert!(disabled("area-both", cx));
    assert!(label("area-both-problem", cx).starts_with("Not yet: 2 tracks have an open end"));

    lay_joined_line(&shell, cx);
    drag_cells(&shell, (-1, -1), (3, 1), cx);
    assert!(!has("area-both-problem", cx));
    click("area-both", cx);
    assert!(read(&shell, cx, |e| e.show_directions));
    assert!(tooltip("undo", cx).starts_with("Undo allow both directions"));
}
