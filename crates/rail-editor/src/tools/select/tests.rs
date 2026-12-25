use std::sync::Arc;

use rail_core::{
    enums::{ParapetType, Platform},
    map::{MapPiece, RailMap},
    track::{SignalAspect, TrackKind, Turn},
};

use super::{ElementEdit, SelectedElement, describe_element};
use crate::{
    Editor,
    editor::tests::*,
    marks::{INVALID_COLOUR, START_COLOUR},
    naming::NameableKind,
    pieces::Piece,
    pointer::{Button, Pointer, Release},
    tools::{Tool, section::SectionEdit},
};

fn selected(editor: &Editor) -> Option<SelectedElement> {
    editor
        .selected_element
        .and_then(|at| describe_element(editor.map(), at))
}

fn moved(gx: i32, gy: i32) -> Pointer {
    Pointer {
        dragged: true,
        ..pointer(gx, gy)
    }
}

fn speed(editor: &Editor, gx: i32, gy: i32) -> f64 {
    editor.map().track_at(gx, gy).unwrap().main_speed
}

fn edit_speed(editor: &mut Editor, main_speed: f64, name: Option<&str>) {
    editor.apply_element_edit(ElementEdit {
        speed_and_length: Some(SectionEdit {
            main_speed,
            main_length: 100.0,
            secondary_speed: None,
            secondary_length: None,
        }),
        name: name.map(str::to_owned),
        aspect: None,
    });
}

#[test]
fn selects_the_track_under_the_click() {
    let mut editor = line_editor();
    click(&mut editor, 1, 0);
    assert_eq!(editor.selected_element, Some(cell(1, 0)));
    assert_eq!(
        selected(&editor),
        Some(SelectedElement {
            track: editor.map().track_id_at(1, 0),
            place: None,
            name: None,
        })
    );
    assert_eq!(
        editor.gesture_marks().outlines,
        [(cell(1, 0), START_COLOUR)]
    );
}

#[test]
fn picks_the_track_of_a_cell_shared_with_a_platform_and_offers_its_name() {
    let editor = editor_with(|map| {
        add_straight(map, 1, 0);
        map.add_platform(Platform::Up, 1, 0);
    });
    let found = describe_element(editor.map(), cell(1, 0)).unwrap();
    assert!(found.track.is_some());
    assert_eq!(found.name, Some((NameableKind::Platform, String::new())));
}

#[test]
fn selects_a_piece_with_no_track() {
    let editor = editor_with(|map| {
        map.add_concourse(4, 4);
        map.add_named_location(6, 6);
        map.add_parapet(ParapetType::Parapet1, 8, 8);
    });
    let at = |gx| describe_element(editor.map(), cell(gx, gx)).unwrap();
    assert_eq!(at(4).place, Some("Concourse"));
    assert_eq!(at(4).name.unwrap().0, NameableKind::Concourse);
    assert_eq!(at(6).place, Some("Named Location"));
    assert_eq!(at(6).name.unwrap().0, NameableKind::NamedLocation);
    assert_eq!(at(8).place, Some("Parapet"));
    assert_eq!(at(8).name, None);
    assert_eq!(describe_element(editor.map(), cell(0, 0)), None);
}

#[test]
fn a_click_on_empty_ground_clears_the_selection() {
    let mut editor = line_editor();
    click(&mut editor, 1, 0);
    editor.pointer_left();
    assert!(editor.selected_element.is_some());
    click(&mut editor, 1, 5);
    assert_eq!(editor.selected_element, None);
}

#[test]
fn drags_out_the_same_area_from_any_corner() {
    for (from, to) in [
        ((0, 0), (3, 2)),
        ((3, 2), (0, 0)),
        ((0, 2), (3, 0)),
        ((3, 0), (0, 2)),
    ] {
        let mut editor = line_editor();
        drag(&mut editor, from, to);
        assert_eq!(editor.selected_area, Some(area(0, 0, 3, 2)));
        assert_eq!(
            editor.gesture_marks().areas,
            [(area(0, 0, 3, 2), START_COLOUR)]
        );
    }
}

#[test]
fn the_area_grows_with_the_pointer_and_takes_the_release() {
    let mut editor = line_editor();
    editor.pointer_down(pointer(0, 0));
    assert_eq!(editor.selected_area, None);
    for gx in [1, 4, 2] {
        assert!(editor.pointer_move(moved(gx, 0)));
        assert_eq!(editor.selected_area.unwrap().right, gx);
    }
    editor.pointer_up(moved(5, 1), Release::Drag);
    assert_eq!(editor.selected_area, Some(area(0, 0, 5, 1)));
}

#[test]
fn a_wobble_leaves_the_selection_alone() {
    let mut editor = line_editor();
    click(&mut editor, 1, 0);
    editor.pointer_down(pointer(1, 0));
    assert!(!editor.pointer_move(pointer(2, 0)));
    editor.pointer_up(pointer(2, 0), Release::Click);
    assert_eq!(editor.selected_area, None);
    assert!(editor.selected_element.is_some());
}

#[test]
fn an_area_dragged_back_to_where_it_began_is_kept() {
    let mut editor = line_editor();
    editor.pointer_down(pointer(1, 0));
    editor.pointer_move(moved(3, 0));
    editor.pointer_move(moved(1, 0));
    editor.pointer_up(moved(1, 0), Release::Click);
    assert_eq!(editor.selected_area, Some(area(1, 0, 1, 0)));
    assert_eq!(editor.selected_element, None);
}

#[test]
fn an_area_and_an_element_replace_each_other() {
    let mut editor = line_editor();
    click(&mut editor, 1, 0);
    drag(&mut editor, (0, 0), (2, 1));
    assert_eq!(editor.selected_element, None);
    click(&mut editor, 1, 0);
    assert_eq!(editor.selected_area, None);
    assert!(editor.selected_element.is_some());
    drag(&mut editor, (0, 0), (2, 1));
    click(&mut editor, 9, 9);
    assert_eq!(editor.selected_area, None);
}

#[test]
fn the_right_button_draws_no_area() {
    let mut editor = line_editor();
    editor.pointer_down(Pointer {
        button: Button::Secondary,
        ..pointer(0, 0)
    });
    assert!(!editor.pointer_move(moved(3, 0)));
    assert_eq!(editor.selected_area, None);
}

#[test]
fn an_edit_follows_undo_and_redo() {
    let mut editor = line_editor();
    click(&mut editor, 1, 0);
    edit_speed(&mut editor, 80.0, None);
    assert_eq!(editor.history().undo_label(), Some("Edit element"));
    editor.undo();
    assert_eq!(speed(&editor, 1, 0), 200.0);
    assert!(editor.selected_element.is_some());
    editor.redo();
    assert_eq!(speed(&editor, 1, 0), 80.0);
}

#[test]
fn an_edit_that_changes_nothing_is_no_step() {
    let mut editor = line_editor();
    edit_speed(&mut editor, 80.0, None);
    click(&mut editor, 1, 0);
    edit_speed(&mut editor, 200.0, Some(""));
    assert_eq!(editor.history().undo_label(), None);
}

#[test]
fn undoes_a_new_name_and_speed_together() {
    let mut editor = editor_with(|map| {
        for gx in [2, 3] {
            add_straight(map, gx, 1);
            map.add_platform(Platform::Up, gx, 1);
        }
    });
    click(&mut editor, 2, 1);
    edit_speed(&mut editor, 80.0, Some(" Alton "));
    assert_eq!(name_on(&editor, 2, 1).as_deref(), Some("Alton"));
    // why: naming one platform names the platforms joined to it, as the Text tool does.
    assert_eq!(name_on(&editor, 3, 1).as_deref(), Some("Alton"));
    editor.undo();
    assert_eq!(speed(&editor, 2, 1), 200.0);
    assert_eq!(name_on(&editor, 2, 1), None);
    editor.redo();
    edit_speed(&mut editor, 80.0, Some("Borden"));
    assert_eq!(name_on(&editor, 3, 1).as_deref(), Some("Borden"));
    edit_speed(&mut editor, 80.0, Some(""));
    assert_eq!(name_on(&editor, 2, 1), None);
}

#[test]
fn changes_only_the_aspects_of_a_signal() {
    let mut editor = editor_with(|map| {
        add(map, TrackKind::Exit, "EXITLEFT", 4, 1);
        add(map, TrackKind::Signal, "SIGNALLEFT", 5, 1);
        add(map, TrackKind::Exit, "EXITRIGHT", 6, 1);
    });
    let before = saved(&editor);
    click(&mut editor, 5, 1);
    editor.apply_element_edit(ElementEdit {
        speed_and_length: None,
        name: None,
        aspect: Some(SignalAspect::Shunt),
    });
    let aspect = |editor: &Editor| editor.map().track_at(5, 1).unwrap().aspect();
    assert_eq!(aspect(&editor), Some(1));
    editor.undo();
    assert_eq!(saved(&editor), before);
    editor.redo();
    assert_eq!(aspect(&editor), Some(1));
}

#[test]
fn delete_takes_the_whole_cell_and_keeps_the_station_name() {
    let mut editor = editor_with(|map| {
        for gx in [2, 3] {
            add_straight(map, gx, 1);
            map.add_platform(Platform::Up, gx, 1);
        }
    });
    editor.name_element(cell(2, 1), "Alton", NameableKind::Platform);
    let before = saved(&editor);
    click(&mut editor, 2, 1);
    editor.delete_selection();
    assert!(!editor.map().has_track_at(2, 1));
    assert_eq!(editor.selected_element, None);
    assert_eq!(name_on(&editor, 3, 1).as_deref(), Some("Alton"));
    editor.undo();
    assert_eq!(saved(&editor), before);
    editor.redo();
    assert!(!editor.map().has_track_at(2, 1));
}

#[test]
fn delete_with_nothing_selected_does_nothing() {
    let mut editor = line_editor();
    editor.delete_selection();
    edit_speed(&mut editor, 1.0, None);
    assert_eq!(editor.revision(), 0);
}

#[test]
fn the_selection_goes_when_undo_takes_its_element_away() {
    let mut editor = Editor::default();
    editor.set_tool(Tool::Add);
    editor.choose_piece(piece(TrackKind::Straight, "STRAIGHTH"));
    click(&mut editor, 2, 1);
    editor.set_tool(Tool::Select);
    click(&mut editor, 2, 1);
    editor.undo();
    assert_eq!(editor.selected_element, None);
}

#[test]
fn an_area_is_deleted_in_one_step() {
    let mut editor = editor_with(|map| (0..4).for_each(|gx| add_straight(map, gx, 0)));
    let before = saved(&editor);
    drag(&mut editor, (1, -1), (2, 1));
    editor.delete_selection();
    assert_eq!(editor.map().total_track(), 2);
    assert_eq!(editor.selected_area, None);
    assert_eq!(editor.history().undo_label(), Some("Delete area"));
    editor.undo();
    assert_eq!(saved(&editor), before);
    editor.redo();
    assert_eq!(editor.map().total_track(), 2);

    drag(&mut editor, (5, 5), (8, 5));
    let revision = editor.revision();
    editor.delete_selection();
    assert_eq!(editor.revision(), revision);
}

#[test]
fn an_area_clears_on_undo_redo_and_load() {
    let mut editor = Editor::default();
    editor.set_tool(Tool::Add);
    editor.choose_piece(piece(TrackKind::Straight, "STRAIGHTH"));
    click(&mut editor, 0, 0);
    editor.set_tool(Tool::Select);
    let empty = Arc::new(RailMap::new());
    let acts: [&dyn Fn(&mut Editor); 3] = [&Editor::undo, &Editor::redo, &|editor| {
        editor.load(Arc::clone(&empty));
    }];
    for act in acts {
        drag(&mut editor, (0, 0), (3, 0));
        assert!(editor.selected_area.is_some());
        act(&mut editor);
        assert_eq!(editor.selected_area, None);
    }
}

const NAMED_AREA: (i32, i32, i32, i32) = (0, 0, 2, 1);

/// A named station on (0,0) to (2,0), selected with the row above it.
fn station() -> Editor {
    let mut editor = editor_with(|map| {
        for gx in 0..=2 {
            add_straight(map, gx, 0);
            map.add_platform(Platform::Up, gx, 0);
        }
    });
    editor.name_element(cell(0, 0), "Alton", NameableKind::Platform);
    drag(&mut editor, (NAMED_AREA.0, NAMED_AREA.1), (2, 1));
    editor.pointer_left();
    editor
}

fn held_at(editor: &Editor) -> (i32, i32) {
    let at = editor.held.as_ref().unwrap().at;
    (at.gx, at.gy)
}

fn held_size(editor: &Editor) -> Option<(i32, i32)> {
    editor
        .held
        .as_ref()
        .map(|held| (held.piece.width, held.piece.height))
}

fn tracks(editor: &Editor, cells: &[(i32, i32)]) -> Vec<bool> {
    cells
        .iter()
        .map(|&(gx, gy)| editor.map().has_track_at(gx, gy))
        .collect()
}

#[test]
fn a_cut_is_shown_where_it_was_until_the_pointer_is_on_the_map() {
    let mut editor = station();
    let before = saved(&editor);
    let copied = editor.cut_selection().unwrap();
    assert!(
        copied.contents.texts.is_empty(),
        "no names for the clipboard"
    );
    let held = editor.held.as_ref().unwrap();
    assert_eq!(held.original, Some(area(0, 0, 2, 1)));
    assert_eq!((held.replaced, held.map.total_track()), (0, 3));
    assert_eq!(held.map.texts().count(), 1);
    assert_eq!(held_at(&editor), (0, 0));
    assert_eq!(editor.gesture_marks().dimmed, Some(area(0, 0, 2, 1)));
    // why: held by its middle, the cell at (1, 1) from its bottom left.
    hover(&mut editor, 10, 5);
    assert_eq!(held_at(&editor), (9, 4));
    editor.pointer_left();
    assert_eq!(held_at(&editor), (9, 4));
    assert_eq!(saved(&editor), before);
}

#[test]
fn a_piece_is_held_by_the_cell_under_the_pointer() {
    let mut editor = station();
    hover(&mut editor, 2, 0);
    editor.copy_selection();
    assert_eq!(held_at(&editor), (0, 0));
    hover(&mut editor, 12, 5);
    click(&mut editor, 12, 5);
    assert_eq!(editor.selected_area, Some(area(10, 5, 12, 6)));
}

#[test]
fn a_cut_moves_in_one_step_with_its_name() {
    let mut editor = station();
    let before = saved(&editor);
    hover(&mut editor, 0, 0);
    editor.cut_selection();
    hover(&mut editor, 20, 5);
    click(&mut editor, 20, 5);
    assert!(editor.held.is_none());
    assert_eq!(editor.map().total_track(), 3);
    assert_eq!(name_on(&editor, 20, 5).as_deref(), Some("Alton"));
    assert_eq!(editor.history().undo_label(), Some("Move area"));
    assert_eq!(editor.selected_area, Some(area(20, 5, 22, 6)));
    let after = saved(&editor);
    editor.undo();
    assert_eq!(saved(&editor), before);
    editor.redo();
    assert_eq!(saved(&editor), after);
}

#[test]
fn a_move_onto_part_of_itself_replaces_nothing() {
    let mut editor = station();
    hover(&mut editor, 0, 0);
    editor.cut_selection();
    hover(&mut editor, 1, 0);
    assert_eq!(editor.held.as_ref().unwrap().replaced, 0);
    click(&mut editor, 1, 0);
    assert_eq!(editor.map().total_track(), 3);
    assert_eq!(
        tracks(&editor, &[(0, 0), (1, 0), (3, 0)]),
        [false, true, true]
    );
    assert_eq!(name_on(&editor, 3, 0).as_deref(), Some("Alton"));
}

#[test]
fn a_cut_put_back_where_it_was_is_no_step() {
    let mut editor = station();
    let (revision, selected_area) = (editor.revision(), editor.selected_area);
    hover(&mut editor, 0, 0);
    editor.cut_selection();
    click(&mut editor, 0, 0);
    assert!(editor.held.is_none());
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.selected_area, selected_area);
}

#[test]
fn pastes_a_second_time_without_names() {
    for cut in [true, false] {
        let mut editor = station();
        hover(&mut editor, 0, 0);
        if cut {
            editor.cut_selection();
        } else {
            editor.copy_selection();
        }
        click(&mut editor, 0, 5);
        assert_eq!(name_on(&editor, 0, 5).is_some(), cut);
        for gy in [10, 15] {
            hover(&mut editor, 1, gy);
            editor.paste(None);
            assert_eq!(editor.held.as_ref().unwrap().original, None);
            click(&mut editor, 1, gy);
            assert_eq!(editor.history().undo_label(), Some("Paste area"));
        }
        assert_eq!(editor.map().total_track(), if cut { 9 } else { 12 });
        assert_eq!(name_on(&editor, 0, 10), None);
        assert_eq!(editor.map().texts().count(), 1);
        editor.undo();
        assert_eq!(editor.map().total_track(), if cut { 6 } else { 9 });
    }
}

#[test]
fn a_cut_stays_a_move_when_paste_is_pressed() {
    let mut editor = station();
    editor.cut_selection();
    editor.paste(None);
    assert!(editor.held.as_ref().unwrap().original.is_some());
}

#[test]
fn counts_what_it_would_replace_and_turns_the_outline_red() {
    let mut editor = station();
    hover(&mut editor, 0, 0);
    editor.copy_selection();
    for (gx, replaced, colour) in [
        (0, 3, INVALID_COLOUR),
        (2, 1, INVALID_COLOUR),
        (3, 0, START_COLOUR),
    ] {
        hover(&mut editor, gx, 0);
        assert_eq!(editor.held.as_ref().unwrap().replaced, replaced);
        assert_eq!(editor.gesture_marks().areas.last().unwrap().1, colour);
    }
}

#[test]
fn nothing_is_picked_up_from_an_empty_area() {
    let mut editor = station();
    drag(&mut editor, (10, 10), (12, 10));
    assert_eq!(editor.cut_selection(), None);
    assert_eq!(editor.copy_selection(), None);
    editor.paste(None);
    assert!(editor.held.is_none());
    let revision = editor.revision();
    for turn in [Turn::Flip, Turn::Right] {
        editor.turn_selection(turn);
    }
    assert!(editor.held.is_none());
    assert_eq!(editor.revision(), revision);
}

#[test]
fn a_right_click_drops_the_piece() {
    let mut editor = station();
    let (revision, selected_area) = (editor.revision(), editor.selected_area);
    editor.cut_selection();
    hover(&mut editor, 10, 10);
    right_click(&mut editor, 10, 10);
    assert!(editor.held.is_none());
    assert_eq!(editor.selected_area, selected_area);
    assert_eq!(editor.revision(), revision);
}

#[test]
fn a_dropped_piece_can_be_pasted_again() {
    let drops: [fn(&mut Editor); 6] = [
        Editor::undo,
        |editor| editor.set_tool(Tool::Add),
        |editor| editor.set_tool(Tool::Select),
        |editor| editor.set_editable(false),
        |editor| {
            editor.escape();
        },
        |editor| {
            let map = Arc::clone(editor.map());
            editor.load(map);
        },
    ];
    for drop in drops {
        let mut editor = station();
        editor.cut_selection();
        drop(&mut editor);
        assert!(editor.held.is_none());
        editor.set_editable(true);
        editor.paste(None);
        assert_eq!(editor.held.as_ref().unwrap().original, None);
    }
}

#[test]
fn paste_from_another_tool_gives_way_to_select() {
    let mut editor = station();
    editor.copy_selection();
    editor.set_tool(Tool::Add);
    editor.paste(None);
    assert_eq!(editor.tool(), Tool::Select);
    click(&mut editor, 10, 10);
    assert_eq!(editor.map().total_track(), 6);
}

#[test]
fn a_held_piece_takes_the_place_of_the_element_panel() {
    let mut editor = station();
    editor.copy_selection();
    editor.drop_piece();
    click(&mut editor, 1, 0);
    assert!(editor.selected_element.is_some());
    editor.paste(None);
    assert_eq!(editor.selected_element, None);
}

#[test]
fn a_piece_stays_held_through_a_drag() {
    let mut editor = station();
    editor.cut_selection();
    drag(&mut editor, (5, 5), (8, 5));
    assert!(editor.held.is_some());
    assert_eq!(editor.selected_area.unwrap().right, 2);
}

fn subtype_at(editor: &Editor, gx: i32, gy: i32) -> Option<rail_core::track::Subtype> {
    editor.map().track_at(gx, gy).map(|t| t.subtype())
}

fn upright() -> rail_core::track::Subtype {
    subtype(TrackKind::Straight, "STRAIGHTV")
}

#[test]
fn flips_an_area_where_it_lies_and_keeps_it_selected() {
    let mut editor = station();
    let before = saved(&editor);
    let selected_area = editor.selected_area;
    editor.turn_selection(Turn::Flip);
    assert!(editor.held.is_none());
    assert_eq!(
        tracks(&editor, &[(0, 0), (0, 1), (2, 1)]),
        [false, true, true]
    );
    assert_eq!(name_on(&editor, 0, 1).as_deref(), Some("Alton"));
    assert_eq!(editor.selected_area, selected_area);
    assert_eq!(editor.history().undo_label(), Some("Turn area"));
    let after = saved(&editor);
    editor.undo();
    assert_eq!(saved(&editor), before);
    editor.redo();
    assert_eq!(saved(&editor), after);
}

#[test]
fn rotates_a_square_where_it_lies() {
    let mut editor = station();
    drag(&mut editor, (0, 0), (2, 2));
    editor.turn_selection(Turn::Right);
    assert!(editor.held.is_none());
    for gy in 0..3 {
        assert_eq!(subtype_at(&editor, 0, gy), Some(upright()));
    }
    assert_eq!(editor.map().total_track(), 3);
}

#[test]
fn picks_up_an_oblong_area_already_rotated() {
    let mut editor = station();
    let before = saved(&editor);
    editor.turn_selection(Turn::Right);
    assert_eq!(held_size(&editor), Some((2, 3)));
    assert!(editor.held.as_ref().unwrap().original.is_some());
    assert_eq!(saved(&editor), before);
    hover(&mut editor, 20, 5);
    click(&mut editor, 20, 5);
    let area = editor.selected_area.unwrap();
    assert!(area.contains(20.0, 5.0));
    assert_eq!((area.right - area.left, area.top - area.bottom), (1, 2));
    assert!(editor.map().tracks().all(|(_, t)| t.subtype() == upright()));
    assert_eq!(
        name_on(&editor, area.left, area.bottom).as_deref(),
        Some("Alton")
    );
    assert_eq!(editor.history().undo_label(), Some("Move area"));
    editor.undo();
    assert_eq!(saved(&editor), before);
}

#[test]
fn keeps_the_grabbed_track_under_the_pointer_when_turned() {
    let mut editor = station();
    hover(&mut editor, 2, 0);
    editor.copy_selection();
    hover(&mut editor, 10, 5);
    let drawn = Arc::clone(&editor.held.as_ref().unwrap().map);
    hover(&mut editor, 10, 6);
    hover(&mut editor, 10, 5);
    assert!(Arc::ptr_eq(&drawn, &editor.held.as_ref().unwrap().map));
    editor.turn_selection(Turn::Left);
    assert!(!Arc::ptr_eq(&drawn, &editor.held.as_ref().unwrap().map));
    click(&mut editor, 10, 5);
    // why: grabbed by the right end of the line, which a left turn makes the top.
    assert_eq!(
        [3, 4, 5, 6].map(|gy| subtype_at(&editor, 10, gy)),
        [Some(upright()), Some(upright()), Some(upright()), None]
    );
}

#[test]
fn pastes_the_turned_copy_again() {
    let mut editor = station();
    editor.cut_selection();
    editor.turn_selection(Turn::Right);
    assert_eq!(editor.copied_piece().unwrap().width, 2);
    hover(&mut editor, 20, 5);
    click(&mut editor, 20, 5);
    hover(&mut editor, 30, 5);
    editor.paste(None);
    assert_eq!(held_size(&editor), Some((2, 3)));
    click(&mut editor, 30, 5);
    let area = editor.selected_area.unwrap();
    assert_eq!(subtype_at(&editor, area.left, area.bottom), Some(upright()));
    assert_eq!(name_on(&editor, area.left, area.bottom), None);
    assert_eq!(editor.map().texts().count(), 1);
}

#[test]
fn a_turned_cut_put_back_still_changes_the_map() {
    let mut editor = station();
    hover(&mut editor, 1, 0);
    editor.cut_selection();
    editor.turn_selection(Turn::Flip);
    hover(&mut editor, 1, 1);
    click(&mut editor, 1, 1);
    assert_eq!(editor.selected_area.unwrap().bottom, 0);
    assert_eq!(editor.history().undo_label(), Some("Move area"));
    assert!(editor.map().has_track_at(1, 1));
}

#[test]
fn a_turned_piece_can_be_dropped_with_nothing_to_undo() {
    let mut editor = station();
    let revision = editor.revision();
    editor.turn_selection(Turn::Left);
    editor.drop_piece();
    assert_eq!(editor.revision(), revision);
}

fn places(editor: &Editor) -> Vec<(f64, f64)> {
    editor
        .map()
        .pictures()
        .map(|(_, p)| (p.location_x(), p.location_y()))
        .collect()
}

fn pictured() -> Editor {
    let mut editor = station();
    drag(&mut editor, (0, 0), (2, 1));
    let mut map = RailMap::clone(editor.map());
    map.add_picture(png("station", 0, 34), 0.0, 1.0).unwrap();
    map.add_picture(png("far away", 1, 34), 30.0, 30.0).unwrap();
    editor.load(Arc::new(map));
    drag(&mut editor, (0, 0), (2, 1));
    editor.pointer_left();
    editor
}

#[test]
fn a_picture_moves_with_its_area_in_one_step() {
    let mut editor = pictured();
    let before = saved(&editor);
    hover(&mut editor, 0, 0);
    editor.cut_selection();
    assert_eq!(editor.held.as_ref().unwrap().map.pictures().count(), 1);
    hover(&mut editor, 10, 5);
    click(&mut editor, 10, 5);
    assert!(places(&editor).contains(&(10.0, 6.0)));
    editor.undo();
    assert_eq!(saved(&editor), before);
    editor.redo();
    assert!(places(&editor).contains(&(10.0, 6.0)));
}

#[test]
fn a_picture_is_deleted_with_its_area() {
    let mut editor = pictured();
    editor.delete_selection();
    assert_eq!(places(&editor), [(30.0, 30.0)]);
}

#[test]
fn refuses_a_paste_with_too_much_in_pictures() {
    let mut editor = pictured();
    editor.copy_selection();
    let mut map = RailMap::clone(editor.map());
    let ids: Vec<_> = map.pictures().map(|(id, _)| id).collect();
    for id in ids {
        map.delete_picture(id);
    }
    for seed in 1..=5_u8 {
        let image = png(&format!("large{seed}"), seed, 2 * 1024 * 1024);
        map.add_picture(image, 50.0 + f64::from(seed), 50.0)
            .unwrap();
    }
    editor.load(Arc::new(map));
    editor.paste(None);
    let before = saved(&editor);
    click(&mut editor, 10, 10);
    assert_eq!(saved(&editor), before);
    assert_eq!(editor.history().undo_label(), None);
    assert!(
        editor
            .problem
            .as_ref()
            .unwrap()
            .contains("“station” takes the railway over 10 MB")
    );
    assert!(editor.held.is_none());
}

fn copied_from(other: &mut Editor, width: i32, cut: bool) -> MapPiece {
    drag(other, (0, 0), (width - 1, 0));
    let piece = if cut {
        other.cut_selection()
    } else {
        other.copy_selection()
    };
    other.drop_piece();
    piece.unwrap()
}

#[test]
fn places_a_piece_from_another_window_without_names() {
    for cut in [true, false] {
        let mut other = editor_with(|map| add_line(map, 0, 3));
        other.commit("Add platform", |map| map.add_platform(Platform::Up, 0, 0));
        other.name_element(cell(0, 0), "Alton", NameableKind::Platform);
        let before = other.map().total_track();
        let piece = copied_from(&mut other, 2, cut);

        let mut empty = Editor::default();
        empty.paste(Some(piece));
        assert_eq!(held_size(&empty), Some((2, 1)));
        assert_eq!(empty.held.as_ref().unwrap().original, None);
        click(&mut empty, 20, 5);
        assert_eq!(empty.map().total_track(), 2);
        assert_eq!(empty.map().texts().count(), 0);
        assert_eq!(other.map().total_track(), before);
    }
}

#[test]
fn pastes_the_last_copy_wherever_it_came_from() {
    let mut a = editor_with(|map| add_line(map, 0, 3));
    let mut b = editor_with(|map| add_line(map, 0, 3));
    let pasted = |editor: &mut Editor, from: Option<MapPiece>| {
        editor.drop_piece();
        editor.paste(from);
        let size = held_size(editor);
        editor.drop_piece();
        size
    };
    assert_eq!(pasted(&mut a, None), None);
    copied_from(&mut a, 1, false);
    let from_b = copied_from(&mut b, 2, false);
    assert_eq!(pasted(&mut a, Some(from_b)), Some((2, 1)));
    assert_eq!(pasted(&mut a, None), Some((2, 1)));
}

#[test]
fn keeps_its_own_copy_when_the_one_from_outside_cannot_be_built() {
    let mut editor = editor_with(|map| add_line(map, 0, 3));
    let good = copied_from(&mut editor, 2, false);
    let outside = MapPiece {
        width: 1,
        ..good.clone()
    };
    let mut empty = Editor::default();
    empty.paste(Some(outside.clone()));
    assert!(empty.held.is_none());
    editor.paste(Some(outside));
    assert_eq!(held_size(&editor), Some((2, 1)));
}

#[test]
fn a_piece_can_be_turned_before_it_is_placed_elsewhere() {
    let mut a = editor_with(|map| add_line(map, 0, 3));
    drag(&mut a, (0, 0), (2, 0));
    a.copy_selection();
    a.turn_selection(Turn::Right);
    let mut b = Editor::default();
    b.paste(a.copied_piece().cloned());
    assert_eq!(held_size(&b), Some((1, 3)));
    click(&mut b, 20, 5);
    assert_eq!(subtype_at(&b, 20, 5), Some(upright()));
    b.paste(None);
    b.turn_selection(Turn::Left);
    assert_eq!(held_size(&b), Some((3, 1)));
}

#[test]
fn a_held_piece_of_any_palette_kind_can_be_deleted_under() {
    let mut editor = station();
    editor.cut_selection();
    editor.delete_selection();
    assert_eq!(editor.map().total_track(), 0);
    assert!(editor.held.is_some());
    editor.undo();
    assert_eq!(editor.map().total_track(), 3);
    assert!(!editor.fill_selection(Piece::Concourse));
}

#[test]
fn a_drag_carries_on_when_the_pointer_comes_back() {
    let mut editor = line_editor();
    editor.pointer_down(pointer(0, 0));
    editor.pointer_move(moved(2, 0));
    editor.pointer_left();
    assert_eq!(editor.selected_area.unwrap().right, 2);
    editor.pointer_move(moved(3, 0));
    assert_eq!(editor.selected_area.unwrap().right, 3);
}
