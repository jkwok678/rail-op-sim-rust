use rail_core::{enums::LinkedType, map::RailMap, track::Subtype};

use crate::{
    Editor,
    marks::{
        END_COLOUR, INVALID_COLOUR, START_COLOUR,
        tests::{add, at, cell, click, editor, empty_map, steps},
    },
    tools::Tool,
};

fn portals() -> RailMap {
    let mut map = empty_map();
    add(&mut map, Subtype::Linked(LinkedType::LinkLeft), 0, 0);
    add(&mut map, Subtype::Linked(LinkedType::LinkRight), 5, 0);
    map
}

fn partnered(editor: &Editor) -> bool {
    let map = editor.map();
    let id = map.track_id_at(0, 0).unwrap();
    map.linked_partner(id) == map.track_id_at(5, 0)
}

#[test]
fn pairs_two_portals_with_two_clicks() {
    let mut editor = editor(portals(), Tool::Link);
    click(&mut editor, at(0, 0));
    assert_eq!(
        editor.gesture_marks().outlines,
        [(cell(0, 0), START_COLOUR)]
    );
    assert!(steps(&editor).is_empty());

    click(&mut editor, at(0, 0));
    click(&mut editor, at(5, 0));
    assert!(partnered(&editor));
    assert_eq!(steps(&editor), ["Link portals"]);
    assert!(editor.gesture_marks().outlines.is_empty());
}

#[test]
fn previews_a_pairing_only_once_a_portal_is_picked() {
    let mut editor = editor(portals(), Tool::Link);
    editor.pointer_move(at(5, 0));
    assert!(editor.gesture_marks().outlines.is_empty());

    click(&mut editor, at(0, 0));
    editor.pointer_move(at(5, 0));
    let marks = editor.gesture_marks();
    assert_eq!(marks.link_line, Some((cell(0, 0), cell(5, 0))));
    assert_eq!(marks.outlines.last(), Some(&(cell(5, 0), END_COLOUR)));

    editor.pointer_move(at(2, 2));
    let marks = editor.gesture_marks();
    assert_eq!(marks.link_line, None);
    assert_eq!(marks.outlines.last(), Some(&(cell(2, 2), INVALID_COLOUR)));

    editor.pointer_left();
    assert_eq!(editor.gesture_marks().outlines.len(), 1);
}

#[test]
fn leaving_the_tool_or_undoing_drops_the_pick() {
    let mut editor = editor(portals(), Tool::Link);
    click(&mut editor, at(0, 0));
    editor.set_tool(Tool::Select);
    editor.set_tool(Tool::Link);
    assert!(editor.gesture_marks().outlines.is_empty());

    click(&mut editor, at(0, 0));
    click(&mut editor, at(5, 0));
    click(&mut editor, at(0, 0));
    editor.undo();
    assert!(!partnered(&editor));
    assert!(editor.gesture_marks().outlines.is_empty());
}
