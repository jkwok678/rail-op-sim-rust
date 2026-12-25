//! The section panel, heatmap controls and restore-all-defaults dialog.

#![cfg(test)]

mod common;

use common::*;
use gpui_kit::{
    Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
    test::TestWindowExt as _,
};
use rail_app::{camera::Camera, settings::Toggle, shell::Shell};
use rail_core::{
    enums::CrossoverType,
    map::RailMap,
    track::{Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_editor::{
    Editor,
    heatmap::{HeatmapKind, heatmap_key},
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

fn straight_h() -> Subtype {
    Subtype::of_kind(TrackKind::Straight)
        .into_iter()
        .find(|subtype| subtype.as_str() == "STRAIGHTH")
        .unwrap()
}

fn crossover_1() -> Subtype {
    Subtype::Crossover(CrossoverType::Crossover1)
}

fn lay_line(shell: &Entity<Shell>, start_x: i32, end_x: i32, cx: &mut VisualTestContext) {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for x in start_x..=end_x {
        map.add_track(
            TrackData::with_options(straight_h(), TrackDataOptions::default()),
            x,
            0,
        )
        .unwrap();
    }
    edit(shell, cx, |editor| editor.load(std::sync::Arc::new(map)));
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

fn label(id: impl Into<gpui_kit::SharedString>, cx: &mut VisualTestContext) -> String {
    let id = id.into();
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

fn toggled(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.find(id).checked() == Some(true))
}

fn value_of(id: &'static str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| {
        let elem = gpui_kit::ElementId::Name(id.into());
        gpui_kit::base::test_support::snapshots(window)
            .into_iter()
            .find(|s| s.path().iter().any(|p| p == &elem) && s.value().is_some())
            .and_then(|s| s.value().map(str::to_owned))
            .unwrap_or_default()
    })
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

fn main_values(shell: &Entity<Shell>, x: i32, cx: &mut VisualTestContext) -> (f64, f64) {
    read(shell, cx, |e| {
        let track = e.map().track_at(x, 0).unwrap();
        (track.main_speed, track.main_length)
    })
}

fn secondary_values(shell: &Entity<Shell>, x: i32, cx: &mut VisualTestContext) -> (f64, f64) {
    read(shell, cx, |e| {
        let track = e.map().track_at(x, 0).unwrap();
        (track.secondary_speed(), track.secondary_length())
    })
}

#[gpui_kit::test]
fn heatmaps_and_key_reverse_with_setting_and_clear_on_tool_leave(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    assert!(!has("section-panel", cx));

    click("tool-section", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Section);
    assert!(has("section-panel", cx));
    assert!(has("heatmap-controls", cx));
    assert!(has("restore-all-defaults", cx));
    assert!(!has("heatmap-key", cx));
    assert!(!has("section-editor", cx));

    click("heatmap-speed", cx);
    assert!(toggled("heatmap-speed", cx));
    assert!(!toggled("heatmap-length", cx));
    assert_eq!(read(&shell, cx, |e| e.heatmap), Some(HeatmapKind::Speed));
    assert_eq!(label("heatmap-key", cx), "Heatmap key, in km/h");
    assert_eq!(
        label("heatmap-bar", cx),
        "Heatmap key, in km/h: low end red, high end violet"
    );
    let expected_normal = heatmap_key(HeatmapKind::Speed, false);
    assert_eq!(
        label("heatmap-stop-0", cx),
        format!("10 km/h #{:06x}", expected_normal[0].colour)
    );
    assert_eq!(
        label("heatmap-stop-6", cx),
        format!("400 km/h #{:06x}", expected_normal[6].colour)
    );

    // Flipping HeatmapRedHigh reverses the legend immediately.
    cx.update(|_, cx| {
        let app = shell.read(cx).app().clone();
        app.update(cx, |app, cx| {
            app.change_settings(|s| s.flip(Toggle::HeatmapRedHigh), cx);
        });
    });
    frame(cx);
    assert_eq!(
        label("heatmap-bar", cx),
        "Heatmap key, in km/h: low end violet, high end red"
    );
    let expected_flipped = heatmap_key(HeatmapKind::Speed, true);
    assert_eq!(
        label("heatmap-stop-0", cx),
        format!("10 km/h #{:06x}", expected_flipped[0].colour)
    );
    assert_eq!(
        label("heatmap-stop-6", cx),
        format!("400 km/h #{:06x}", expected_flipped[6].colour)
    );

    click("heatmap-length", cx);
    assert!(!toggled("heatmap-speed", cx));
    assert!(toggled("heatmap-length", cx));
    assert_eq!(read(&shell, cx, |e| e.heatmap), Some(HeatmapKind::Length));
    assert_eq!(label("heatmap-key", cx), "Heatmap key, in m");
    let expected_len = heatmap_key(HeatmapKind::Length, true);
    assert_eq!(
        label("heatmap-stop-6", cx),
        format!("3000 m #{:06x}", expected_len[6].colour)
    );

    click("heatmap-length", cx);
    assert_eq!(read(&shell, cx, |e| e.heatmap), None);
    assert!(!has("heatmap-key", cx));

    // Leaving the section tool hides the panel and clears the heatmap.
    click("heatmap-speed", cx);
    click("tool-select", cx);
    assert_eq!(read(&shell, cx, |e| e.heatmap), None);
    assert!(!has("section-panel", cx));
}

#[gpui_kit::test]
fn legend_shows_only_while_section_is_selected_and_heatmap_is_off(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    lay_line(&shell, 0, 1, cx);
    click("tool-section", cx);
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 0, 0, cx);
    assert!(has("section-editor", cx));
    assert!(has("track-status-legend", cx));

    click("heatmap-speed", cx);
    assert!(!has("track-status-legend", cx));

    click("heatmap-speed", cx);
    assert!(has("track-status-legend", cx));
}

#[gpui_kit::test]
fn prefills_from_first_track_resyncs_on_new_selection_and_revision(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    let first = map
        .add_track(
            TrackData::with_options(straight_h(), TrackDataOptions::default()),
            0,
            0,
        )
        .unwrap();
    map.set_main_speed(first, 80.0);
    map.set_main_length(first, 150.0);
    let second = map
        .add_track(
            TrackData::with_options(straight_h(), TrackDataOptions::default()),
            1,
            0,
        )
        .unwrap();
    map.set_main_speed(second, 40.0);
    map.set_main_length(second, 90.0);
    edit(&shell, cx, |editor| editor.load(std::sync::Arc::new(map)));

    click("tool-section", cx);
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 0, 0, cx);
    assert_eq!(
        label("section-summary", cx),
        "1 track selected \u{2014} total 150 m"
    );
    assert_eq!(
        label("section-range", cx),
        "Start (0, 0) \u{2192} End (0, 0)"
    );
    assert_eq!(value_of("section-main-speed", cx), "80");
    assert_eq!(value_of("section-main-length", cx), "150");

    // Local edits survive unrelated renders.
    replace_in("section-main-speed", "55", cx);
    assert_eq!(value_of("section-main-speed", cx), "55");

    // Selecting a new section re-syncs the draft from its first track.
    click_cell(&shell, 1, 0, cx);
    assert_eq!(value_of("section-main-speed", cx), "80");
    assert_eq!(value_of("section-main-length", cx), "240");
    assert_eq!(
        label("section-summary", cx),
        "2 tracks selected \u{2014} total 240 m"
    );
    assert_eq!(
        label("section-range", cx),
        "Start (0, 0) \u{2192} End (1, 0)"
    );

    // Clicking empty ground cancels the section; selecting the second track prefills from it.
    click_cell(&shell, 0, 5, cx);
    click_cell(&shell, 1, 0, cx);
    click_cell(&shell, 1, 0, cx);
    assert_eq!(value_of("section-main-speed", cx), "40");
    assert_eq!(value_of("section-main-length", cx), "90");
}

#[gpui_kit::test]
fn validates_applies_with_button_and_enter_clears_section_and_undoes(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    lay_line(&shell, 0, 2, cx);
    click("tool-section", cx);
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 2, 0, cx);
    assert_eq!(
        label("section-summary", cx),
        "3 tracks selected \u{2014} total 300 m"
    );

    for bad in ["0", "-5", "5e", "Infinity", ""] {
        replace_in("section-main-speed", bad, cx);
        click("section-apply", cx);
        assert!(has("section-editor", cx), "{bad}");
        assert_eq!(
            label("section-main-speed", cx),
            "Main Speed (km/h), refused"
        );
        assert_eq!(main_values(&shell, 0, cx), (200.0, 100.0));
    }

    // Applying via Enter submits and clears section, keeping tints.
    replace_in("section-main-speed", "80", cx);
    replace_in("section-main-length", "450", cx);
    keys("enter", cx);
    assert!(!has("section-editor", cx));
    assert!(read(&shell, cx, |e| e.section.start.is_none()
        && e.section.cells.is_empty()));
    assert_eq!(
        read(&shell, cx, |e| e.standing_marks().track_tints.len()),
        3
    );
    for x in 0..3 {
        assert_eq!(main_values(&shell, x, cx), (80.0, 150.0));
    }

    click("undo", cx);
    for x in 0..3 {
        assert_eq!(main_values(&shell, x, cx), (200.0, 100.0));
    }
    click("redo", cx);
    for x in 0..3 {
        assert_eq!(main_values(&shell, x, cx), (80.0, 150.0));
    }

    // Short total over 3 tracks never leaves any track at 0 m.
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 2, 0, cx);
    replace_in("section-main-length", "1", cx);
    click("section-apply", cx);
    assert!(!has("section-editor", cx));
    for x in 0..3 {
        assert_eq!(main_values(&shell, x, cx).1, 1.0);
    }
}

#[gpui_kit::test]
fn dual_path_section_prefills_and_applies_secondary_values(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    let cross = map
        .add_track(
            TrackData::with_options(crossover_1(), TrackDataOptions::default()),
            0,
            0,
        )
        .unwrap();
    map.set_main_speed(cross, 120.0);
    map.set_main_length(cross, 140.0);
    map.set_secondary_speed(cross, 60.0);
    map.set_secondary_length(cross, 90.0);
    edit(&shell, cx, |editor| editor.load(std::sync::Arc::new(map)));

    click("tool-section", cx);
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 0, 0, cx);
    assert!(has("section-secondary-speed", cx));
    assert!(has("section-secondary-length", cx));
    assert_eq!(value_of("section-main-speed", cx), "120");
    assert_eq!(value_of("section-main-length", cx), "140");
    assert_eq!(value_of("section-secondary-speed", cx), "60");
    assert_eq!(value_of("section-secondary-length", cx), "90");

    replace_in("section-main-speed", "100", cx);
    replace_in("section-main-length", "200", cx);
    replace_in("section-secondary-speed", "50", cx);
    replace_in("section-secondary-length", "75", cx);
    click("section-apply", cx);

    assert!(!has("section-editor", cx));
    assert_eq!(main_values(&shell, 0, cx), (100.0, 200.0));
    assert_eq!(secondary_values(&shell, 0, cx), (50.0, 75.0));
}

#[gpui_kit::test]
fn defaults_restores_section_and_keeps_editor_open_and_cancel_clears(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    lay_line(&shell, 0, 2, cx);
    edit(&shell, cx, |editor| {
        editor.set_tool(Tool::Section);
    });
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 2, 0, cx);
    replace_in("section-main-speed", "80", cx);
    replace_in("section-main-length", "450", cx);
    click("section-apply", cx);

    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 2, 0, cx);
    click("section-defaults", cx);
    assert!(has("section-editor", cx));
    assert_eq!(value_of("section-main-speed", cx), "200");
    assert_eq!(value_of("section-main-length", cx), "300");
    click("section-apply", cx);
    assert!(!has("section-editor", cx));
    for x in 0..3 {
        assert_eq!(main_values(&shell, x, cx), (200.0, 100.0));
    }

    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 2, 0, cx);
    click("section-cancel", cx);
    assert!(!has("section-editor", cx));
    assert!(has("section-panel", cx));
    assert!(read(&shell, cx, |e| e.section.start.is_none()));
}

#[gpui_kit::test]
fn restore_all_defaults_confirms_respects_cancel_and_escape_and_keeps_directions(
    cx: &mut TestAppContext,
) {
    let (_folder, shell, cx) = open(cx);
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    let near = map
        .add_track(
            TrackData::with_options(straight_h(), TrackDataOptions::default()),
            0,
            0,
        )
        .unwrap();
    map.set_main_speed(near, 80.0);
    let far = map
        .add_track(
            TrackData::with_options(crossover_1(), TrackDataOptions::default()),
            50,
            0,
        )
        .unwrap();
    map.set_main_length(far, 30.0);
    map.set_secondary_speed(far, 40.0);
    map.set_secondary_length(far, 50.0);
    // why: add `far` before the direction so topology revalidation does not prune an isolated track.
    assert!(map.add_preferred_direction(near, 3, 5));
    edit(&shell, cx, |editor| editor.load(std::sync::Arc::new(map)));

    click("tool-section", cx);
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 0, 0, cx);

    // Cancel does nothing.
    click("restore-all-defaults", cx);
    assert!(has("restore-all-dialog", cx));
    assert_eq!(label("restore-all-dialog", cx), "Restore all defaults?");
    assert!(label("restore-all-description", cx).contains("out of view"));
    click("restore-all-cancel", cx);
    assert!(!has("restore-all-dialog", cx));
    assert!(has("section-editor", cx));
    assert_eq!(main_values(&shell, 0, cx), (80.0, 100.0));
    assert_eq!(main_values(&shell, 50, cx), (200.0, 30.0));
    assert_eq!(secondary_values(&shell, 50, cx), (40.0, 50.0));
    assert!(read(&shell, cx, |e| e.history().undo_label().is_none()));

    // Escape closes only the confirmation dialog.
    click("restore-all-defaults", cx);
    assert!(has("restore-all-dialog", cx));
    keys("escape", cx);
    assert!(!has("restore-all-dialog", cx));
    assert!(has("section-editor", cx));

    // Backdrop click closes only the confirmation dialog.
    click("restore-all-defaults", cx);
    assert!(has("restore-all-dialog", cx));
    let corner = point(px(12.), px(12.));
    cx.simulate_mouse_down(corner, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(corner, MouseButton::Left, Modifiers::default());
    frame(cx);
    assert!(!has("restore-all-dialog", cx));
    assert!(has("section-editor", cx));

    // Confirming restores every track, keeps directions, clears section, and is undoable.
    click("restore-all-defaults", cx);
    click("restore-all-confirm", cx);
    assert!(!has("restore-all-dialog", cx));
    assert!(!has("section-editor", cx));
    assert_eq!(main_values(&shell, 0, cx), (200.0, 100.0));
    assert_eq!(main_values(&shell, 50, cx), (200.0, 100.0));
    assert_eq!(secondary_values(&shell, 50, cx), (200.0, 100.0));
    assert_eq!(
        read(&shell, cx, |e| e
            .map()
            .track_at(0, 0)
            .unwrap()
            .preferred_directions()
            .len()),
        1
    );

    click("undo", cx);
    assert_eq!(main_values(&shell, 0, cx), (80.0, 100.0));
    assert_eq!(main_values(&shell, 50, cx), (200.0, 30.0));
    assert_eq!(secondary_values(&shell, 50, cx), (40.0, 50.0));
    assert_eq!(
        read(&shell, cx, |e| e
            .map()
            .track_at(0, 0)
            .unwrap()
            .preferred_directions()
            .len()),
        1
    );
    click("redo", cx);
    assert_eq!(main_values(&shell, 0, cx), (200.0, 100.0));
    assert_eq!(main_values(&shell, 50, cx), (200.0, 100.0));
    assert_eq!(secondary_values(&shell, 50, cx), (200.0, 100.0));
}

#[gpui_kit::test]
fn unit_converter_updates_speed_and_length_fields(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    lay_line(&shell, 0, 0, cx);
    click("tool-section", cx);
    click_cell(&shell, 0, 0, cx);
    click_cell(&shell, 0, 0, cx);

    replace_in("section-conv-kmh", "160.9344", cx);
    assert_eq!(value_of("section-conv-mph", cx), "100");

    replace_in("section-conv-m", "2000", cx);
    assert_eq!(label("section-conv-imperial", cx), "1 mi 19 ch 9.2 yd");
}
