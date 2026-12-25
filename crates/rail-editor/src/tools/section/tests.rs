use super::SectionEdit;
use crate::{
    Editor,
    marks::{
        END_COLOUR, INVALID_COLOUR, START_COLOUR,
        tests::{at, cell, click, editor, line, steps},
    },
    tools::Tool,
};

fn section() -> Editor {
    editor(line(0, 4), Tool::Section)
}

fn speed(editor: &Editor, x: i32) -> f64 {
    editor.map().track_at(x, 0).unwrap().main_speed
}

fn change(main_speed: f64) -> SectionEdit {
    SectionEdit {
        main_speed,
        main_length: 250.0,
        secondary_speed: None,
        secondary_length: None,
    }
}

#[test]
fn selects_the_route_between_two_clicks() {
    let mut editor = section();
    click(&mut editor, at(1, 0));
    assert_eq!(editor.section.start, Some(cell(1, 0)));

    click(&mut editor, at(3, 0));
    let route = [cell(1, 0), cell(2, 0), cell(3, 0)];
    assert_eq!(editor.section.end, Some(cell(3, 0)));
    assert_eq!(editor.section.cells, route);
    let marks = editor.gesture_marks();
    assert_eq!(marks.section, route);
    assert_eq!(
        marks.outlines,
        [(cell(1, 0), START_COLOUR), (cell(3, 0), END_COLOUR)]
    );
}

#[test]
fn a_click_on_empty_ground_abandons_the_selection_and_its_tints() {
    let mut editor = section();
    click(&mut editor, at(1, 0));
    click(&mut editor, at(1, 5));
    assert_eq!(editor.section.start, None);
    assert!(!editor.section.tinted);
}

#[test]
fn previews_the_route_to_the_hovered_track_not_to_the_start() {
    let mut editor = section();
    editor.pointer_move(at(3, 0));
    assert!(editor.gesture_marks().route_line.is_empty());

    click(&mut editor, at(1, 0));
    editor.pointer_move(at(1, 0));
    assert!(editor.gesture_marks().route_line.is_empty());

    editor.pointer_move(at(3, 0));
    let marks = editor.gesture_marks();
    assert_eq!(marks.route_line, [cell(1, 0), cell(2, 0), cell(3, 0)]);
    assert_eq!(marks.outlines.last(), Some(&(cell(3, 0), END_COLOUR)));

    editor.pointer_move(at(3, 4));
    assert_eq!(editor.gesture_marks().outlines.len(), 1);
}

#[test]
fn a_track_with_no_way_to_it_is_outlined_as_refused() {
    let mut map = line(0, 4);
    crate::marks::tests::add(
        &mut map,
        rail_core::track::Subtype::Straight(rail_core::enums::StraightType::StraightH),
        0,
        3,
    );
    let mut editor = editor(map, Tool::Section);
    click(&mut editor, at(1, 0));
    editor.pointer_move(at(0, 3));
    assert_eq!(
        editor.gesture_marks().outlines.last(),
        Some(&(cell(0, 3), INVALID_COLOUR))
    );
}

#[test]
fn applies_speed_and_length_to_every_selected_track_as_one_step() {
    let mut editor = section();
    click(&mut editor, at(1, 0));
    click(&mut editor, at(3, 0));
    editor.apply_section_edit(change(80.0));

    assert_eq!([1, 2, 3].map(|x| speed(&editor, x)), [80.0; 3]);
    assert_eq!(speed(&editor, 0), 200.0);
    assert_eq!(steps(&editor), ["Change speed & length"]);
    assert!(editor.gesture_marks().section.is_empty());
    assert_eq!(editor.standing_marks().track_tints.len(), 3);

    editor.restore_section();
    assert_eq!(speed(&editor, 2), 200.0);
    assert_eq!(steps(&editor).last().unwrap(), "Restore section defaults");
}

#[test]
fn restoring_all_defaults_clears_the_section() {
    let mut editor = section();
    click(&mut editor, at(1, 0));
    click(&mut editor, at(3, 0));
    editor.apply_section_edit(change(80.0));
    editor.restore_all_defaults();

    assert_eq!(speed(&editor, 2), 200.0);
    assert_eq!(editor.section.start, None);
    assert!(editor.section.cells.is_empty());
    assert_eq!(steps(&editor).last().unwrap(), "Restore all defaults");
}

#[test]
fn undo_and_leaving_drop_the_selection() {
    let mut editor = section();
    click(&mut editor, at(1, 0));
    click(&mut editor, at(3, 0));
    editor.apply_section_edit(change(80.0));
    editor.undo();
    assert_eq!(editor.section.start, None);

    click(&mut editor, at(1, 0));
    editor.pointer_move(at(3, 0));
    editor.set_tool(Tool::Select);
    assert!(editor.gesture_marks().outlines.is_empty());
    assert!(!editor.section.tinted);
}
