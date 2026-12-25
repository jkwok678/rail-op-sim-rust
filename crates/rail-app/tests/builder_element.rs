//! The selected-element panel, used as a person uses it.

#![cfg(test)]

mod common;

use std::sync::Arc;

use common::*;
use gpui_kit::{
    Bounds, Entity, Modifiers, Pixels, Point, SharedString, TestAppContext, VisualTestContext,
    point, px, test::TestWindowExt as _,
};
use rail_app::{camera::Camera, shell::Shell};
use rail_core::{
    enums::{ParapetType, Platform},
    map::RailMap,
    track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_editor::{
    Editor,
    naming::{NameableKind, name_at},
    tools::Tool,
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

fn subtype(kind: TrackKind, name: &str) -> Subtype {
    Subtype::of_kind(kind)
        .into_iter()
        .find(|s| s.as_str() == name)
        .unwrap()
}

fn build_fixture() -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    // (0, 0): straight horizontal with platform
    map.add_track(
        TrackData::with_options(
            subtype(TrackKind::Straight, "STRAIGHTH"),
            TrackDataOptions::default(),
        ),
        0,
        0,
    )
    .unwrap();
    map.add_platform(Platform::Up, 0, 0);
    // (1, 0): switch
    map.add_track(
        TrackData::with_options(
            subtype(TrackKind::Switch, "SWITCH1"),
            TrackDataOptions::default(),
        ),
        1,
        0,
    )
    .unwrap();
    // (2, 0): crossover
    map.add_track(
        TrackData::with_options(
            subtype(TrackKind::Crossover, "CROSSOVER6"),
            TrackDataOptions::default(),
        ),
        2,
        0,
    )
    .unwrap();
    // (3, 0): flyover
    map.add_track(
        TrackData::with_options(
            subtype(TrackKind::Flyover, "FLYOVER12"),
            TrackDataOptions::default(),
        ),
        3,
        0,
    )
    .unwrap();
    // (4, 0): signal (4-aspect by default)
    map.add_track(
        TrackData::with_options(
            subtype(TrackKind::Signal, "SIGNALLEFT"),
            TrackDataOptions::default(),
        ),
        4,
        0,
    )
    .unwrap();
    // (5, 0): bridge / underpass
    map.add_track(
        TrackData::with_options(
            subtype(TrackKind::BridgeUnderpass, "BRIDGE1"),
            TrackDataOptions::default(),
        ),
        5,
        0,
    )
    .unwrap();
    // (0, 2): named location (no track)
    map.add_named_location(0, 2);
    // (1, 2): concourse (no track)
    map.add_concourse(1, 2);
    // (5, 2): parapet (no track)
    map.add_parapet(ParapetType::Parapet1, 5, 2);
    map
}

fn load_fixture(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let map = build_fixture();
    edit(shell, cx, |editor| editor.load(Arc::new(map)));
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

fn label(id: &str, cx: &mut VisualTestContext) -> String {
    let id = SharedString::from(id.to_owned());
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

fn tooltip(id: &'static str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.find(id).description().unwrap_or_default().to_owned())
}

fn pressed(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.find(id).checked() == Some(true))
}

fn bounds(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, _| window.find(id).bounds())
}

fn replace_in(id: &'static str, text: &str, cx: &mut VisualTestContext) {
    click(id, cx);
    keys("cmd-a backspace", cx);
    if !text.is_empty() {
        cx.update(|window, cx| window.input(text, cx));
        frame(cx);
    }
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    frame(cx);
}

fn track_values(shell: &Entity<Shell>, x: i32, y: i32, cx: &mut VisualTestContext) -> (f64, f64) {
    read(shell, cx, |e| {
        let id = e.map().track_id_at(x, y).unwrap();
        let track = e.map().track(id).unwrap();
        (track.main_speed, track.main_length)
    })
}

fn secondary_values(
    shell: &Entity<Shell>,
    x: i32,
    y: i32,
    cx: &mut VisualTestContext,
) -> (f64, f64) {
    read(shell, cx, |e| {
        let id = e.map().track_id_at(x, y).unwrap();
        let track = e.map().track(id).unwrap();
        (track.secondary_speed(), track.secondary_length())
    })
}

fn name_value(
    shell: &Entity<Shell>,
    x: i32,
    y: i32,
    kind: NameableKind,
    cx: &mut VisualTestContext,
) -> String {
    read(shell, cx, |e| name_at(e.map(), x, y, kind).unwrap())
}

#[gpui_kit::test]
fn shows_only_while_something_is_selected_and_closes_cleanly(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);
    assert!(!has("element-panel", cx));

    click_cell(&shell, 0, 0, cx);
    assert!(has("element-panel", cx));
    assert_eq!(label("element-panel", cx), "Selected element");
    assert_eq!(label("element-title", cx), "Straight · SH");
    assert_eq!(label("element-position", cx), "Position (0, 0)");
    assert_eq!(label("element-direction", cx), "Direction: Not set");
    assert!(!has("element-secondary-speed", cx));
    assert!(!has("aspect-4", cx));
    assert!(has("element-apply", cx));
    assert!(tooltip("element-delete", cx).starts_with("Delete ("));

    // Focus an input, then close via button: shortcuts must still reach the window.
    replace_in("element-main-speed", "99", cx);
    click("element-close", cx);
    assert!(!has("element-panel", cx));
    keys("2", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);
}

#[gpui_kit::test]
fn edits_name_speed_and_length_as_one_step_and_resyncs_on_undo(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 0, 0, cx);
    assert_eq!(label("element-name", cx), "Platform Name");
    replace_in("element-name", "  Alton  ", cx);
    replace_in("element-main-speed", "80", cx);
    replace_in("element-main-length", "150", cx);
    click("element-apply", cx);

    assert_eq!(
        name_value(&shell, 0, 0, NameableKind::Platform, cx),
        "Alton"
    );
    assert_eq!(track_values(&shell, 0, 0, cx), (80.0, 150.0));

    // Undo reverts map and re-syncs draft fields so a subsequent apply writes the old values.
    click("undo", cx);
    assert_eq!(name_value(&shell, 0, 0, NameableKind::Platform, cx), "");
    assert_eq!(track_values(&shell, 0, 0, cx), (200.0, 100.0));
    assert!(read(&shell, cx, |e| e.history().undo_label().is_none()));

    // Redo re-syncs fields forward again.
    click("redo", cx);
    assert_eq!(
        name_value(&shell, 0, 0, NameableKind::Platform, cx),
        "Alton"
    );
    assert_eq!(track_values(&shell, 0, 0, cx), (80.0, 150.0));
    click("undo", cx);
    assert_eq!(name_value(&shell, 0, 0, NameableKind::Platform, cx), "");
    assert_eq!(track_values(&shell, 0, 0, cx), (200.0, 100.0));

    // Applying without typing again must not bring back the stale draft "Alton" / 80 / 150.
    click("element-apply", cx);
    assert_eq!(name_value(&shell, 0, 0, NameableKind::Platform, cx), "");
    assert_eq!(track_values(&shell, 0, 0, cx), (200.0, 100.0));
    assert!(read(&shell, cx, |e| e.history().undo_label().is_none()));
}

#[gpui_kit::test]
fn edits_secondary_path_for_switch_crossover_and_flyover(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    for (x, speed, length) in [(1, "40", "60"), (2, "50", "70"), (3, "65", "85")] {
        click_cell(&shell, x, 0, cx);
        assert!(!has("element-name", cx));
        assert!(has("element-secondary-speed", cx));
        assert!(has("element-secondary-length", cx));
        replace_in("element-secondary-speed", speed, cx);
        replace_in("element-secondary-length", length, cx);
        click("element-apply", cx);

        let expected = (
            speed.parse::<f64>().unwrap(),
            length.parse::<f64>().unwrap(),
        );
        assert_eq!(secondary_values(&shell, x, 0, cx), expected, "x={x}");
    }
}

#[gpui_kit::test]
fn refuses_invalid_numbers_without_applying_partial_edits(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 1, 0, cx);
    replace_in("element-main-speed", "80", cx);
    for bad in ["", "0", "-5", "5e", "Infinity", "nan", "1,5"] {
        replace_in("element-secondary-speed", bad, cx);
        click("element-apply", cx);
        assert_eq!(
            label("element-refused", cx),
            "Speed and length must be more than 0.",
            "{bad}"
        );
        assert_eq!(
            label("element-secondary-speed", cx),
            "Secondary Speed (km/h), refused",
            "{bad}"
        );
        assert_eq!(
            label("element-main-speed", cx),
            "Main Speed (km/h)",
            "{bad}"
        );
        assert_eq!(track_values(&shell, 1, 0, cx), (200.0, 100.0), "{bad}");
    }

    replace_in("element-secondary-speed", "40", cx);
    click("element-apply", cx);
    assert!(!has("element-refused", cx));
    assert_eq!(track_values(&shell, 1, 0, cx).0, 80.0);
    assert_eq!(secondary_values(&shell, 1, 0, cx).0, 40.0);
}

#[gpui_kit::test]
fn enter_submits_from_track_and_name_fields(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 0, 0, cx);
    replace_in("element-main-speed", "110", cx);
    keys("enter", cx);
    assert_eq!(track_values(&shell, 0, 0, cx).0, 110.0);

    replace_in("element-name", "Waterloo", cx);
    keys("enter", cx);
    assert_eq!(
        name_value(&shell, 0, 0, NameableKind::Platform, cx),
        "Waterloo"
    );
}

#[gpui_kit::test]
fn edits_signal_aspect_and_resyncs_on_undo(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 4, 0, cx);
    assert!(pressed("aspect-4", cx));
    assert!(!pressed("aspect-2", cx));

    click("aspect-2", cx);
    assert!(pressed("aspect-2", cx));
    // Picking an aspect does not change the map until Apply.
    let aspect_now = read(&shell, cx, |e| {
        let id = e.map().track_id_at(4, 0).unwrap();
        e.map().track(id).unwrap().aspect()
    });
    assert_eq!(aspect_now, Some(SignalAspect::FourAspect.value()));

    replace_in("element-main-speed", "90", cx);
    click("element-apply", cx);
    let aspect_after = read(&shell, cx, |e| {
        let id = e.map().track_id_at(4, 0).unwrap();
        e.map().track(id).unwrap().aspect()
    });
    assert_eq!(aspect_after, Some(SignalAspect::TwoAspect.value()));
    assert_eq!(track_values(&shell, 4, 0, cx).0, 90.0);

    click("undo", cx);
    assert!(pressed("aspect-4", cx));
    assert_eq!(track_values(&shell, 4, 0, cx).0, 200.0);

    click_cell(&shell, 0, 0, cx);
    assert!(!has("aspect-4", cx));
}

#[gpui_kit::test]
fn edits_and_clears_names_for_all_nameable_kinds(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    for (x, y, kind, expected_label, new_name) in [
        (0, 2, NameableKind::NamedLocation, "Location Name", "York"),
        (1, 2, NameableKind::Concourse, "Concourse Name", "West Hall"),
        (0, 0, NameableKind::Platform, "Platform Name", "Platform 1"),
        (
            5,
            0,
            NameableKind::BridgeUnderpass,
            "Bridge / Underpass Name",
            "River Bridge",
        ),
    ] {
        click_cell(&shell, x, y, cx);
        assert_eq!(label("element-name", cx), expected_label);
        replace_in("element-name", new_name, cx);
        click("element-apply", cx);
        assert_eq!(name_value(&shell, x, y, kind, cx), new_name);

        replace_in("element-name", "", cx);
        click("element-apply", cx);
        assert_eq!(name_value(&shell, x, y, kind, cx), "");
    }
}

#[gpui_kit::test]
fn drops_stale_draft_when_selecting_another_cell(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 0, 0, cx);
    replace_in("element-main-speed", "0", cx);
    click("element-apply", cx);
    assert!(has("element-refused", cx));

    click_cell(&shell, 1, 0, cx);
    assert!(!has("element-refused", cx));
    // Applying untouched switch leaves its speed at default 200.
    click("element-apply", cx);
    assert_eq!(track_values(&shell, 1, 0, cx).0, 200.0);
}

#[gpui_kit::test]
fn parapet_has_no_apply_and_delete_button_undoes(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 5, 2, cx);
    assert_eq!(label("element-title", cx), "Parapet");
    assert!(!has("element-apply", cx));
    assert!(has("element-close", cx));
    assert!(has("element-delete", cx));

    click("element-delete", cx);
    assert!(!has("element-panel", cx));
    assert!(read(&shell, cx, |e| e.map().parapet_at(5, 2).is_none()));
    keys("2", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);

    click("undo", cx);
    assert!(read(&shell, cx, |e| e.map().parapet_at(5, 2).is_some()));
}

#[gpui_kit::test]
fn panel_occludes_clicks_to_the_map(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 0, 0, cx);
    assert!(has("element-panel", cx));

    // Clicking inside the panel (away from buttons/inputs) must not clear selection on the map.
    let inside = bounds("element-position", cx).center();
    cx.simulate_mouse_move(inside, None, Modifiers::default());
    cx.simulate_click(inside, Modifiers::default());
    frame(cx);
    assert!(has("element-panel", cx));
    assert_eq!(
        read(&shell, cx, |e| e.selected_element.map(|c| (c.gx, c.gy))),
        Some((0, 0))
    );
}

#[gpui_kit::test]
fn escape_closes_panel_after_editing_and_shortcuts_keep_working(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    load_fixture(&shell, cx);

    click_cell(&shell, 0, 0, cx);
    replace_in("element-main-speed", "99", cx);
    keys("escape", cx);
    assert!(!has("element-panel", cx));
    assert_eq!(track_values(&shell, 0, 0, cx), (200.0, 100.0));
    keys("2", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);
}
