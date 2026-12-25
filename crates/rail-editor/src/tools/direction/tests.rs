use super::DirectionMode;
use crate::{
    Editor,
    marks::{
        END_COLOUR, PREVIEW_ERASE_COLOUR, START_COLOUR, START_ERASE_COLOUR,
        tests::{at, cell, click, editor, line, right_click, steps},
    },
    tools::Tool,
};

fn direction() -> Editor {
    editor(line(0, 4), Tool::Direction)
}

fn directed(editor: &Editor, x: i32) -> bool {
    editor
        .map()
        .track_at(x, 0)
        .unwrap()
        .has_preferred_direction()
}

#[test]
fn assigns_directions_along_the_route_between_two_clicks() {
    let mut editor = direction();
    click(&mut editor, at(0, 0));
    assert_eq!(editor.direction.start, Some(cell(0, 0)));
    assert_eq!(
        editor.gesture_marks().outlines,
        [(cell(0, 0), START_COLOUR)]
    );

    click(&mut editor, at(4, 0));
    assert!(directed(&editor, 2));
    assert_eq!(editor.direction.start, None);
    assert_eq!(steps(&editor), ["Set directions"]);
}

#[test]
fn erase_mode_removes_the_directions_along_the_route() {
    let mut editor = direction();
    click(&mut editor, at(0, 0));
    click(&mut editor, at(4, 0));
    editor.set_direction_mode(DirectionMode::Erase);

    click(&mut editor, at(0, 0));
    editor.pointer_move(at(4, 0));
    let marks = editor.gesture_marks();
    assert_eq!(marks.route_colour, PREVIEW_ERASE_COLOUR);
    assert_eq!(
        marks.outlines,
        [(cell(0, 0), START_ERASE_COLOUR), (cell(4, 0), END_COLOUR)]
    );

    click(&mut editor, at(4, 0));
    assert!(!directed(&editor, 2));
    assert_eq!(steps(&editor).last().unwrap(), "Erase directions");
}

#[test]
fn clicking_the_start_again_cancels_the_gesture() {
    let mut editor = direction();
    click(&mut editor, at(1, 0));
    click(&mut editor, at(1, 0));
    assert_eq!(editor.direction.start, None);
    assert!(steps(&editor).is_empty());
}

#[test]
fn is_not_taken_up_while_the_railway_is_not_joined() {
    let mut map = line(0, 4);
    crate::marks::tests::add(
        &mut map,
        rail_core::track::Subtype::Straight(rail_core::enums::StraightType::StraightH),
        0,
        3,
    );
    let editor = editor(map, Tool::Direction);
    assert_eq!(editor.tool(), Tool::Select);
}

#[test]
fn right_click_clears_every_direction_on_one_track() {
    let mut editor = direction();
    click(&mut editor, at(0, 0));
    click(&mut editor, at(4, 0));
    right_click(&mut editor, at(2, 0));
    assert!(!directed(&editor, 2));
    assert!(directed(&editor, 3));
    assert_eq!(steps(&editor).last().unwrap(), "Clear directions");
}

#[test]
fn previews_the_legs_from_the_pending_start() {
    let mut editor = direction();
    click(&mut editor, at(0, 0));
    editor.pointer_move(at(3, 0));
    assert_eq!(editor.gesture_marks().route_legs.len(), 4);

    editor.pointer_left();
    assert!(editor.gesture_marks().route_legs.is_empty());

    editor.set_direction_mode(DirectionMode::Set);
    assert!(editor.gesture_marks().outlines.is_empty());
}
