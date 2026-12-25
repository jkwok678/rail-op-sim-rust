use std::sync::Arc;

use rail_core::{
    elements::Font,
    enums::Platform,
    map::{RailMap, TextId, pictures::PictureImage, pictures::create_picture_image},
};

use super::{LabelKind, PendingText};
use crate::{
    Editor,
    marks::{
        LabelRef,
        tests::{at, at_point, cell, click, editor, empty_map, line, right_click, steps},
    },
    naming::NameableKind,
    pointer::{Cursor, GridPoint, Pointer, Release},
    tools::Tool,
};

fn font() -> Font {
    Font::new("sans-serif", 12.0)
}

/// Bytes that pass for a PNG of that size in pixels; no size is read from a short one.
fn image(name: &str, size: Option<(u32, u32)>) -> Arc<PictureImage> {
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
    if let Some((width, height)) = size {
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
    }
    bytes.extend_from_slice(name.as_bytes());
    Arc::new(create_picture_image(name, &bytes).unwrap())
}

fn point(x: f64, y: f64) -> GridPoint {
    GridPoint { x, y }
}

fn text_tool(map: RailMap) -> Editor {
    editor(map, Tool::Text)
}

/// A label at (2, 2), and a pointer on it.
fn with_label() -> (Editor, TextId) {
    let mut editor = text_tool(empty_map());
    editor.place_text(point(2.0, 2.0), "Hello", font());
    let id = editor.map().texts().next().unwrap().0;
    (editor, id)
}

fn on(id: TextId, x: f64, y: f64) -> Pointer {
    Pointer {
        text: Some(id),
        ..at_point(x, y)
    }
}

fn label_at(editor: &Editor, id: TextId) -> (f64, f64) {
    let text = editor.map().text(id).unwrap();
    (text.location_x(), text.location_y())
}

fn picture_places(editor: &Editor) -> Vec<(f64, f64)> {
    editor
        .map()
        .pictures()
        .map(|(_, p)| (p.location_x(), p.location_y()))
        .collect()
}

fn drag(editor: &mut Editor, from: Pointer, to: Pointer) {
    editor.pointer_down(from);
    assert!(editor.pointer_move(to));
    editor.pointer_up(to, Release::Drag);
}

#[test]
fn a_click_on_empty_ground_asks_for_text_there() {
    let mut editor = text_tool(empty_map());
    click(&mut editor, at_point(1.25, 0.3125));
    assert_eq!(
        editor.label.pending,
        Some(PendingText::Place(point(1.25, 0.3125)))
    );
    assert!(steps(&editor).is_empty());
}

#[test]
fn a_click_on_a_text_opens_it_and_a_stale_one_is_ignored() {
    let (mut editor, id) = with_label();
    click(&mut editor, on(id, 2.5, 2.0));
    assert_eq!(editor.label.pending, Some(PendingText::Edit(id)));

    editor.undo();
    click(&mut editor, on(id, 2.0, 2.0));
    assert_eq!(
        editor.label.pending,
        Some(PendingText::Place(point(2.0, 2.0)))
    );
}

#[test]
fn places_trimmed_text_and_nothing_for_an_empty_one() {
    let (mut editor, id) = with_label();
    editor.place_text(point(0.0, 0.0), "  ", font());
    assert_eq!(editor.map().texts().count(), 1);
    assert_eq!(label_at(&editor, id), (2.0, 2.0));
    assert_eq!(steps(&editor), ["Add text"]);
}

#[test]
fn a_drag_moves_the_text_keeping_the_grab_offset() {
    let (mut editor, id) = with_label();
    editor.pointer_down(on(id, 2.25, 2.0));
    assert!(editor.pointer_move(at_point(3.25, 2.0)));
    assert_eq!(
        editor.gesture_marks().moved,
        Some((LabelRef::Text(id), point(3.0, 2.0)))
    );
    assert_eq!(label_at(&editor, id), (2.0, 2.0));

    editor.pointer_up(at_point(3.25, 2.0), Release::Drag);
    assert_eq!(label_at(&editor, id), (3.0, 2.0));
    assert_eq!(steps(&editor).last().unwrap(), "Move text");
    assert_eq!(editor.gesture_marks().moved, None);
}

#[test]
fn a_press_that_does_not_drag_is_a_click() {
    let (mut editor, id) = with_label();
    editor.pointer_down(on(id, 2.25, 2.0));
    editor.pointer_up(on(id, 2.3, 2.0), Release::Click);
    assert_eq!(editor.label.pending, Some(PendingText::Edit(id)));
    assert_eq!(steps(&editor), ["Add text"]);
}

#[test]
fn a_cancelled_or_abandoned_drag_leaves_the_text() {
    let (mut editor, id) = with_label();
    editor.pointer_down(on(id, 2.0, 2.0));
    editor.pointer_move(at_point(4.0, 2.0));
    editor.pointer_up(at_point(4.0, 2.0), Release::Cancelled);
    assert_eq!(editor.label.pending, None);

    editor.pointer_down(on(id, 2.0, 2.0));
    editor.pointer_move(at_point(4.0, 2.0));
    editor.pointer_left();
    assert!(!editor.pointer_move(at_point(5.0, 2.0)));
    assert_eq!(label_at(&editor, id), (2.0, 2.0));
}

#[test]
fn right_click_deletes_the_text_under_the_pointer() {
    let (mut editor, id) = with_label();
    right_click(&mut editor, on(id, 2.0, 2.0));
    assert_eq!(editor.map().texts().count(), 0);
    assert_eq!(steps(&editor).last().unwrap(), "Delete text");
}

#[test]
fn the_cursor_says_whether_there_is_something_to_drag() {
    let (mut editor, id) = with_label();
    editor.pointer_move(at(0, 0));
    assert_eq!(editor.cursor(), Cursor::Text);
    editor.pointer_move(on(id, 2.0, 2.0));
    assert_eq!(editor.cursor(), Cursor::Move);
}

#[test]
fn updating_a_text_edits_restyles_or_deletes_it() {
    let (mut editor, id) = with_label();
    editor.update_text(id, " Depot ", Some(Font::new("serif", 20.0)));
    let text = editor.map().text(id).unwrap();
    assert_eq!(text.readable_text(), "Depot");
    assert_eq!(text.font().family, "serif");
    assert_eq!(steps(&editor).last().unwrap(), "Edit text");

    editor.update_text(id, "  ", None);
    assert_eq!(editor.map().texts().count(), 0);
    assert_eq!(steps(&editor).last().unwrap(), "Delete text");
}

#[test]
fn a_platform_is_named_from_a_click_on_its_track() {
    let mut map = line(0, 2);
    map.add_platform(Platform::Up, 1, 0);
    let mut editor = text_tool(map);
    click(&mut editor, at(1, 0));
    assert_eq!(
        editor.label.pending_name,
        Some((cell(1, 0), NameableKind::Platform))
    );

    editor.name_element(cell(1, 0), "Ashfield", NameableKind::Platform);
    assert_eq!(editor.label.pending_name, None);
    assert_eq!(steps(&editor), ["Name element"]);

    editor.name_element(cell(1, 0), " ", NameableKind::Platform);
    assert_eq!(steps(&editor).last().unwrap(), "Remove name");
}

#[test]
fn each_click_places_the_chosen_picture_stored_once() {
    let mut editor = text_tool(empty_map());
    editor.set_label_kind(LabelKind::Picture);
    click(&mut editor, at_point(1.0, 1.0));
    assert!(steps(&editor).is_empty());

    editor.set_picture(Some(image("station", None)));
    click(&mut editor, at_point(1.25, 0.5));
    editor.set_picture(Some(image("station", None)));
    click(&mut editor, at_point(2.5, -1.0));
    assert_eq!(picture_places(&editor), [(1.25, 0.5), (2.5, -1.0)]);
    assert_eq!(editor.map().picture_images().len(), 1);
    assert_eq!(steps(&editor), ["Add picture", "Add picture"]);
    assert_eq!(editor.label.pending, None);
}

#[test]
fn a_picture_over_the_limit_says_why() {
    let mut editor = text_tool(empty_map());
    editor.set_label_kind(LabelKind::Picture);
    for i in 0..6 {
        let mut bytes = vec![0; 2 * 1024 * 1024 - 1024];
        bytes[..9].copy_from_slice(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, i]);
        let name = if i == 5 { "one more" } else { "big" };
        let image = create_picture_image(name, &bytes).unwrap();
        editor.set_picture(Some(Arc::new(image)));
        click(&mut editor, at(0, 0));
    }
    assert_eq!(editor.map().pictures().count(), 5);
    let problem = editor.problem.unwrap();
    assert!(problem.contains("“one more” takes the railway over 10 MB"));
}

#[test]
fn drags_and_removes_a_picture_while_adding_either_kind() {
    for kind in [LabelKind::Text, LabelKind::Picture] {
        let mut editor = text_tool(empty_map());
        editor.set_label_kind(LabelKind::Picture);
        editor.set_picture(Some(image("plan", Some((32, 16)))));
        click(&mut editor, at_point(1.0, 1.0));
        editor.set_label_kind(kind);

        drag(&mut editor, at_point(2.5, 0.5), at_point(3.0, 1.0));
        assert_eq!(picture_places(&editor), [(1.5, 1.5)]);
        right_click(&mut editor, at_point(2.0, 1.0));
        assert_eq!(editor.map().pictures().count(), 0);
        assert_eq!(
            steps(&editor),
            ["Add picture", "Move picture", "Delete picture"]
        );
    }
}

#[test]
fn text_wins_over_pictures_and_the_last_picture_over_earlier_ones() {
    let (mut editor, id) = with_label();
    editor.set_label_kind(LabelKind::Picture);
    for name in ["below", "above"] {
        editor.set_picture(Some(image(name, Some((64, 64)))));
        click(&mut editor, at_point(1.0, 3.0));
    }

    right_click(&mut editor, on(id, 2.0, 2.0));
    assert_eq!(editor.map().texts().count(), 0);
    assert_eq!(editor.map().pictures().count(), 2);

    right_click(&mut editor, at_point(2.0, 2.0));
    let names: Vec<_> = editor
        .map()
        .pictures()
        .map(|(_, p)| p.image().name().to_owned())
        .collect();
    assert_eq!(names, ["below"]);
}

#[test]
fn the_ghost_lies_where_a_click_would_place_the_picture() {
    let mut editor = text_tool(empty_map());
    editor.set_label_kind(LabelKind::Picture);
    let chosen = image("station", None);
    editor.set_picture(Some(Arc::clone(&chosen)));
    editor.label.step = Some(16);
    editor.pointer_move(at_point(1.875, -0.15625));
    assert_eq!(editor.cursor(), Cursor::Crosshair);
    assert_eq!(
        editor.gesture_marks().picture_ghost,
        Some((chosen, point(1.5, -0.5)))
    );

    editor.pointer_left();
    assert_eq!(editor.gesture_marks().picture_ghost, None);
}

#[test]
fn steps_place_and_move_a_picture_by_its_corner() {
    let mut editor = text_tool(empty_map());
    editor.set_label_kind(LabelKind::Picture);
    editor.set_picture(Some(image("plan", Some((32, 32)))));
    editor.label.step = Some(16);
    click(&mut editor, at_point(1.875, -0.15625));
    assert_eq!(picture_places(&editor), [(1.5, -0.5)]);

    editor.label.step = Some(4);
    drag(
        &mut editor,
        at_point(1.5625, -0.625),
        at_point(1.90625, -0.625),
    );
    assert_eq!(picture_places(&editor), [(1.75, -0.5)]);
}

#[test]
fn steps_place_and_move_a_text_on_the_middle_line_of_its_row() {
    let (mut editor, id) = with_label();
    editor.label.step = Some(16);
    click(&mut editor, at_point(1.25, 1.5625));
    assert_eq!(
        editor.label.pending,
        Some(PendingText::Place(point(1.0, 2.0)))
    );

    drag(&mut editor, on(id, 2.1875, 1.875), at_point(3.125, 2.5));
    assert_eq!(label_at(&editor, id), (3.0, 3.0));
}
