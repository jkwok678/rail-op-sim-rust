//! The text tool panel and the text and naming dialogs, used as a person uses them.

#![cfg(test)]

mod common;

use std::sync::Arc;

use common::*;
use gpui_kit::{
    Bounds, Entity, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, px,
    test::TestWindowExt as _,
};
use rail_app::{camera::Camera, shell::Shell};
use rail_core::{
    elements::Font,
    map::{RailMap, pictures::create_picture_image},
    timetable::Cell,
    track::{Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_editor::{
    Editor,
    naming::{NameableKind, name_at},
    pointer::GridPoint,
    tools::{
        Tool,
        text::{LabelKind, PendingText},
    },
};

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

const PNG_1X1_ALT: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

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

fn bounds(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, _| window.find(id).bounds())
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    frame(cx);
}

fn press_key(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = gpui_kit::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    frame(cx);
}

fn type_text(text: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(text);
    frame(cx);
}

fn subtype(kind: TrackKind, name: &str) -> Subtype {
    Subtype::of_kind(kind)
        .into_iter()
        .find(|s| s.as_str() == name)
        .unwrap()
}

#[gpui_kit::test]
fn text_panel_shows_only_with_text_tool_and_follows_toolbar(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    assert!(!has("text-panel", cx));

    click("tool-text", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Text);
    assert!(has("text-panel", cx));
    assert_eq!(label("text-panel", cx), "Text and pictures");
    assert_eq!(read(&shell, cx, |e| e.label.kind), LabelKind::Text);
    assert_eq!(read(&shell, cx, |e| e.label.step), None);
    assert!(!has("choose-picture", cx));

    let bar = bounds("builder-toolbar", cx);
    let panel = bounds("text-panel", cx);
    assert_eq!(panel.origin, bar.origin + point(px(56.), px(0.)));

    click("tool-select", cx);
    assert!(!has("text-panel", cx));
}

#[gpui_kit::test]
fn pixel_step_outlasts_tool_changes(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    click("tool-text", cx);
    click("pixel-step-8", cx);
    assert_eq!(read(&shell, cx, |e| e.label.step), Some(8));

    click("tool-select", cx);
    assert!(!has("text-panel", cx));
    click("tool-text", cx);
    assert_eq!(read(&shell, cx, |e| e.label.step), Some(8));

    click("pixel-step-4", cx);
    assert_eq!(read(&shell, cx, |e| e.label.step), Some(4));

    click("pixel-step-free", cx);
    assert_eq!(read(&shell, cx, |e| e.label.step), None);
}

#[gpui_kit::test]
fn picture_mode_lists_distinct_images_selects_and_clears(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    let station = Arc::new(create_picture_image("station.png", PNG_1X1).unwrap());
    let alt = Arc::new(create_picture_image("depot.png", PNG_1X1_ALT).unwrap());
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    map.add_picture(Arc::clone(&station), 0.0, 0.0).unwrap();
    map.add_picture(Arc::clone(&station), 4.0, 4.0).unwrap();
    map.add_picture(Arc::clone(&alt), 2.0, 2.0).unwrap();
    edit(&shell, cx, |editor| editor.load(Arc::new(map)));

    click("tool-text", cx);
    click("label-kind-picture", cx);
    assert_eq!(read(&shell, cx, |e| e.label.kind), LabelKind::Picture);
    assert!(has("choose-picture", cx));
    assert!(has("picture-choice-0", cx));
    assert!(has("picture-choice-1", cx));
    assert!(!has("picture-choice-2", cx));
    assert_eq!(label("picture-choice-0", cx), "station.png");
    assert_eq!(label("picture-choice-1", cx), "depot.png");
    assert_eq!(
        label("picture-hint", cx),
        "Choose a picture to place on the map."
    );
    assert!(!has("picture-clear", cx));

    click("picture-choice-0", cx);
    assert!(read(&shell, cx, |e| e.label.picture.is_some()));
    assert_eq!(
        label("picture-hint", cx),
        "Click the map to place its top left corner. Press Escape to stop."
    );
    assert!(has("picture-clear", cx));

    click("picture-clear", cx);
    assert!(read(&shell, cx, |e| e.label.picture.is_none()));
    assert!(!has("picture-clear", cx));
    assert_eq!(
        label("picture-hint", cx),
        "Choose a picture to place on the map."
    );

    click("picture-choice-1", cx);
    assert!(read(&shell, cx, |e| e.label.picture.is_some()));
    press_key("escape", cx);
    assert!(read(&shell, cx, |e| e.label.picture.is_none()));
    assert_eq!(read(&shell, cx, |e| e.label.kind), LabelKind::Picture);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Text);

    press_key("escape", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Select);
}

#[gpui_kit::test]
fn text_dialog_places_new_text_with_font_options(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    click("tool-text", cx);
    click_cell(&shell, 2, 1, cx);

    assert!(has("label-dialog", cx));
    assert_eq!(label("label-dialog-title", cx), "Add Text");

    type_text("  North Junction  ", cx);
    click("text-style-bold", cx);
    click("text-style-italic", cx);
    click("text-style-underline", cx);
    click("text-style-strikethrough", cx);

    click("text-size", cx);
    keys("cmd-a backspace", cx);
    type_text("18", cx);
    press_key("enter", cx);

    assert!(!has("label-dialog", cx));
    read(&shell, cx, |editor| {
        let texts: Vec<_> = editor.map().texts().collect();
        assert_eq!(texts.len(), 1);
        let (_, text) = texts[0];
        assert_eq!(text.readable_text(), "North Junction");
        let font = text.font();
        assert_eq!(font.point_size, 18.0);
        assert_eq!(font.bold, Some(true));
        assert_eq!(font.italic, Some(true));
        assert_eq!(font.underline, Some(true));
        assert_eq!(font.strikethrough, Some(true));
        assert_eq!(font.family, "JetBrains Mono Variable");
    });

    // why: focus must return to the shell so keyboard shortcuts keep working.
    keys("2", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);
}

#[gpui_kit::test]
fn text_dialog_edits_existing_text_and_clears_to_delete(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    let mut font = Font::new("Fraunces", 18.0);
    font.bold = Some(true);
    let id = map.create_add_text(1.0, 2.0, "Hello", font);
    edit(&shell, cx, |editor| editor.load(Arc::new(map)));

    click("tool-text", cx);
    edit(&shell, cx, |editor| {
        editor.label.pending = Some(PendingText::Edit(id));
    });
    assert!(has("label-dialog", cx));
    assert_eq!(label("label-dialog-title", cx), "Edit Text");

    type_text(" World", cx);
    click("label-dialog-confirm", cx);
    assert!(!has("label-dialog", cx));
    read(&shell, cx, |editor| {
        let text = editor.map().text(id).unwrap();
        assert_eq!(text.readable_text(), "Hello World");
        assert_eq!(text.font().family, "Fraunces");
        assert_eq!(text.font().point_size, 18.0);
        assert_eq!(text.font().bold, Some(true));
    });

    // Clearing the text deletes the label.
    edit(&shell, cx, |editor| {
        editor.label.pending = Some(PendingText::Edit(id));
    });
    keys("cmd-a backspace", cx);
    click("label-dialog-confirm", cx);
    assert!(!has("label-dialog", cx));
    assert!(read(&shell, cx, |editor| editor.map().text(id).is_none()));
}

#[gpui_kit::test]
fn text_dialog_cancels_cleanly_and_clears_draft_on_target_change(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    click("tool-text", cx);

    edit(&shell, cx, |editor| {
        editor.label.pending = Some(PendingText::Place(GridPoint { x: 1.0, y: 2.0 }));
    });
    type_text("draft", cx);
    edit(&shell, cx, |editor| {
        editor.label.pending = Some(PendingText::Place(GridPoint { x: 3.0, y: 4.0 }));
    });
    click("label-dialog-confirm", cx);
    // Draft was cleared when target changed, so nothing empty is placed.
    assert_eq!(read(&shell, cx, |e| e.map().texts().count()), 0);

    // Cancel via button, Escape, and backdrop click; tool stays Text.
    for way in ["cancel", "escape", "backdrop"] {
        edit(&shell, cx, |editor| {
            editor.label.pending = Some(PendingText::Place(GridPoint { x: 0.0, y: 0.0 }));
        });
        assert!(has("label-dialog", cx));
        type_text("ignored", cx);
        match way {
            "cancel" => click("label-dialog-cancel", cx),
            "escape" => press_key("escape", cx),
            _ => {
                cx.simulate_click(point(px(5.), px(5.)), Modifiers::default());
                frame(cx);
            }
        }
        assert!(!has("label-dialog", cx), "{way}");
        assert_eq!(read(&shell, cx, Editor::tool), Tool::Text, "{way}");
        assert_eq!(read(&shell, cx, |e| e.map().texts().count()), 0, "{way}");
    }

    keys("2", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);
}

fn map_name_switch_check(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    edit(shell, cx, |editor| {
        editor.label.pending_name = Some((Cell { gx: 1, gy: 0 }, NameableKind::NamedLocation));
    });
    edit(shell, cx, |editor| {
        editor.label.pending_name = Some((Cell { gx: 2, gy: 0 }, NameableKind::Concourse));
    });
    assert_eq!(label("label-dialog-title", cx), "Name Concourse");
    type_text("Concourse A", cx);
    click("label-dialog-confirm", cx);
    assert_eq!(
        read(shell, cx, |e| name_at(
            e.map(),
            2,
            0,
            NameableKind::Concourse
        )),
        Some("Concourse A".to_owned())
    );
    assert_eq!(
        read(shell, cx, |e| name_at(
            e.map(),
            1,
            0,
            NameableKind::NamedLocation
        )),
        Some("Ashfield".to_owned())
    );
}

#[gpui_kit::test]
fn name_element_dialog_sets_switches_and_removes_names(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    map.add_named_location(1, 0);
    map.add_concourse(2, 0);
    let platform_opts = TrackDataOptions {
        platform1: true,
        ..TrackDataOptions::default()
    };
    map.add_track(
        TrackData::with_options(subtype(TrackKind::Straight, "STRAIGHTH"), platform_opts),
        3,
        0,
    )
    .unwrap();
    map.add_track(
        TrackData::with_options(
            subtype(TrackKind::BridgeUnderpass, "BRIDGE1"),
            TrackDataOptions::default(),
        ),
        4,
        0,
    )
    .unwrap();
    edit(&shell, cx, |editor| editor.load(Arc::new(map)));

    click("tool-text", cx);

    // Titles match each element kind.
    for (cell, kind, expected_title) in [
        (
            Cell { gx: 1, gy: 0 },
            NameableKind::NamedLocation,
            "Name Location",
        ),
        (
            Cell { gx: 2, gy: 0 },
            NameableKind::Concourse,
            "Name Concourse",
        ),
        (
            Cell { gx: 3, gy: 0 },
            NameableKind::Platform,
            "Name Platform",
        ),
        (
            Cell { gx: 4, gy: 0 },
            NameableKind::BridgeUnderpass,
            "Name Bridge / Underpass",
        ),
    ] {
        edit(&shell, cx, |editor| {
            editor.label.pending_name = Some((cell, kind));
        });
        assert_eq!(label("label-dialog-title", cx), expected_title);
        press_key("escape", cx);
        assert!(!has("label-dialog", cx));
        assert_eq!(read(&shell, cx, Editor::tool), Tool::Text);
    }

    // Click the NamedLocation cell on the map to open the dialog, name it, then remove it.
    click_cell(&shell, 1, 0, cx);
    assert_eq!(label("label-dialog-title", cx), "Name Location");
    type_text("  Ashfield  ", cx);
    press_key("enter", cx);
    assert!(!has("label-dialog", cx));
    assert_eq!(
        read(&shell, cx, |e| name_at(
            e.map(),
            1,
            0,
            NameableKind::NamedLocation
        )),
        Some("Ashfield".to_owned())
    );

    // Reopen, switch target to another element, and verify the draft updates.
    map_name_switch_check(&shell, cx);

    // Reopen, Escape leaves it intact.
    click_cell(&shell, 1, 0, cx);
    type_text(" Extra", cx);
    press_key("escape", cx);
    assert_eq!(
        read(&shell, cx, |e| name_at(
            e.map(),
            1,
            0,
            NameableKind::NamedLocation
        )),
        Some("Ashfield".to_owned())
    );

    // Clearing the name removes it.
    click_cell(&shell, 1, 0, cx);
    keys("cmd-a backspace", cx);
    click("label-dialog-confirm", cx);
    assert_eq!(
        read(&shell, cx, |e| name_at(
            e.map(),
            1,
            0,
            NameableKind::NamedLocation
        )),
        Some(String::new())
    );

    // Shortcuts still work after closing.
    keys("2", cx);
    assert_eq!(read(&shell, cx, Editor::tool), Tool::Add);
}
