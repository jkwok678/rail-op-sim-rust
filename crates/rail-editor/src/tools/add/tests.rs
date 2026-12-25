use rail_core::{
    enums::{ParapetType, Platform},
    map::{NamedRef, TrackId},
    track::{SignalAspect, TrackKind},
};

use crate::{
    Editor,
    editor::tests::*,
    pieces::{Piece, fill_area},
    tools::Tool,
};

fn picked(piece: Piece) -> Editor {
    let mut editor = Editor::default();
    editor.set_tool(Tool::Add);
    editor.choose_piece(piece);
    editor
}

fn pick(editor: &mut Editor, piece: Piece) {
    editor.set_tool(Tool::Add);
    editor.choose_piece(piece);
}

fn track_id(editor: &Editor, gx: i32, gy: i32) -> TrackId {
    editor.map().track_id_at(gx, gy).unwrap()
}

const AREA: (i32, i32, i32, i32) = (0, 0, 2, 1);

fn select_area(editor: &mut Editor) {
    editor.set_tool(Tool::Select);
    drag(editor, (AREA.0, AREA.1), (AREA.2, AREA.3));
}

fn straight_piece() -> Piece {
    piece(TrackKind::Straight, "STRAIGHTH")
}

#[test]
fn places_the_chosen_track_as_one_step() {
    let mut editor = picked(straight_piece());
    click(&mut editor, 2, 3);
    assert_eq!(editor.map().track_at(2, 3).unwrap().subtype(), straight());
    assert_eq!(editor.history().undo_label(), Some("Add straight track"));
}

#[test]
fn skips_a_cell_another_track_occupies() {
    let mut editor = picked(straight_piece());
    click(&mut editor, 0, 0);
    let revision = editor.revision();
    pick(&mut editor, piece(TrackKind::Straight, "STRAIGHTV"));
    click(&mut editor, 0, 0);
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.map().track_at(0, 0).unwrap().subtype(), straight());
}

#[test]
fn does_nothing_with_no_piece_chosen() {
    let mut editor = Editor::default();
    editor.set_tool(Tool::Add);
    click(&mut editor, 0, 0);
    assert_eq!(editor.revision(), 0);
}

#[test]
fn places_a_parapet() {
    let mut editor = picked(Piece::Parapet(ParapetType::Parapet3));
    click(&mut editor, 4, 5);
    assert_eq!(
        editor.map().parapet_at(4, 5).unwrap().parapet_type,
        ParapetType::Parapet3
    );
    assert_eq!(editor.history().undo_label(), Some("Add parapet"));
}

#[test]
fn right_click_takes_the_platform_before_the_track() {
    let mut editor = picked(straight_piece());
    click(&mut editor, 0, 0);
    pick(&mut editor, Piece::Platform(Platform::Up));
    click(&mut editor, 0, 0);
    assert!(editor.map().track_at(0, 0).unwrap().has_platform());

    right_click(&mut editor, 0, 0);
    assert!(!editor.map().track_at(0, 0).unwrap().has_platform());
    right_click(&mut editor, 0, 0);
    assert!(!editor.map().has_track_at(0, 0));
    assert_eq!(editor.history().undo_label(), Some("Delete element"));
}

#[test]
fn right_click_keeps_a_station_name_until_its_last_part_goes() {
    let mut editor = editor_with(|map| {
        map.add_concourse(0, 0);
        map.add_concourse(1, 0);
        add(map, TrackKind::BridgeUnderpass, "BRIDGE1", 2, 0);
        let label = map.create_add_text(
            0.0,
            2.0,
            "Alton",
            rail_core::elements::Font::new("Arial", 12.0),
        );
        map.link_local_text(0, 0, label);
    });
    assert_eq!(name_on(&editor, 2, 0).as_deref(), Some("Alton"));
    let concourse_name = |editor: &Editor, gx| {
        let map = editor.map();
        map.concourse_at(gx, 0)
            .and_then(|id| map.name_of(NamedRef::Concourse(id)))
    };
    editor.set_tool(Tool::Add);
    right_click(&mut editor, 0, 0);
    assert!(editor.map().concourse_at(0, 0).is_none());
    assert!(concourse_name(&editor, 1).is_some());
    right_click(&mut editor, 2, 0);
    assert!(concourse_name(&editor, 1).is_some());
    right_click(&mut editor, 1, 0);
    assert_eq!(editor.map().texts().count(), 0);
}

#[test]
fn right_click_takes_a_named_location_first() {
    let mut editor = editor_with(|map| {
        add_straight(map, 0, 0);
        map.add_named_location(0, 0);
    });
    editor.set_tool(Tool::Add);
    right_click(&mut editor, 0, 0);
    assert!(editor.map().named_location_at(0, 0).is_none());
    assert!(editor.map().has_track_at(0, 0));
}

#[test]
fn shows_the_piece_on_the_hovered_cell() {
    let mut editor = picked(straight_piece());
    assert_eq!(editor.gesture_marks().ghost, None);
    hover(&mut editor, 4, -1);
    assert_eq!(
        editor.gesture_marks().ghost,
        Some((straight_piece(), cell(4, -1)))
    );
    editor.pointer_left();
    assert_eq!(editor.gesture_marks().ghost, None);
    hover(&mut editor, 4, -1);
    editor.set_tool(Tool::Select);
    assert_eq!(editor.gesture_marks().ghost, None);
}

#[test]
fn fills_every_empty_cell_in_one_step() {
    let mut editor = editor_with(|map| {
        add(map, TrackKind::Straight, "STRAIGHTV", 0, 0);
        map.add_concourse(1, 1);
    });
    select_area(&mut editor);
    assert!(editor.fill_selection(straight_piece()));
    assert_eq!(editor.map().total_track(), 5);
    assert_ne!(editor.map().track_at(0, 0).unwrap().subtype(), straight());
    assert!(!editor.map().has_track_at(1, 1));
    assert_eq!(editor.history().undo_label(), Some("Fill area"));
    assert!(editor.selected_area.is_some());
    editor.undo();
    assert_eq!(editor.map().total_track(), 1);
}

#[test]
fn fills_signals_with_the_aspect_of_the_piece() {
    let mut editor = Editor::default();
    select_area(&mut editor);
    let signal = Piece::Track(
        subtype(TrackKind::Signal, "SIGNALUP"),
        SignalAspect::ThreeAspect,
    );
    assert!(editor.fill_selection(signal));
    let aspects: Vec<_> = editor.map().tracks().map(|(_, t)| t.aspect()).collect();
    assert_eq!(aspects, [Some(SignalAspect::ThreeAspect.value()); 6]);
}

#[test]
fn fills_platforms_only_where_the_track_takes_them() {
    let mut editor = editor_with(|map| {
        add_straight(map, 0, 0);
        add(map, TrackKind::Straight, "STRAIGHTV", 1, 0);
        add_straight(map, 2, 0);
        map.add_level_crossing(2, 0);
    });
    select_area(&mut editor);
    assert!(editor.fill_selection(Piece::Platform(Platform::Up)));
    let has = |gx| editor.map().track_at(gx, 0).unwrap().has_platform();
    assert_eq!([has(0), has(1), has(2)], [true, false, false]);
    assert_eq!(editor.map().total_track(), 3);
}

#[test]
fn fills_named_locations_on_empty_cells_and_track_that_takes_them() {
    let mut editor = editor_with(|map| {
        add_straight(map, 0, 0);
        map.add_platform(Platform::Up, 0, 0);
        add_straight(map, 1, 0);
    });
    select_area(&mut editor);
    editor.fill_selection(Piece::NamedLocation);
    assert!(editor.map().named_location_at(0, 0).is_none());
    assert!(editor.map().named_location_at(1, 0).is_some());
    assert_eq!(editor.map().named_locations().count(), 5);
}

#[test]
fn filling_does_the_same_to_each_cell_as_a_click() {
    let named = || {
        editor_with(|map| {
            map.add_concourse(3, 0);
            map.create_add_link_text(
                3,
                0,
                "Ayton",
                true,
                rail_core::elements::Font::new("Arial", 12.0),
            );
        })
    };
    let mut clicked = named();
    clicked.set_tool(Tool::Add);
    clicked.choose_piece(Piece::Concourse);
    for gx in 0..=2 {
        for gy in 0..=1 {
            click(&mut clicked, gx, gy);
        }
    }
    let mut filled = named();
    select_area(&mut filled);
    filled.fill_selection(Piece::Concourse);
    assert_eq!(saved(&filled), saved(&clicked));
}

#[test]
fn filling_where_nothing_fits_changes_nothing() {
    let mut editor = editor_with(|map| {
        map.add_concourse(0, 0);
    });
    drag(&mut editor, (0, 0), (0, 0));
    assert!(editor.selected_area.is_some());
    for refused in [
        straight_piece(),
        Piece::Concourse,
        Piece::Parapet(ParapetType::Parapet1),
        Piece::NamedLocation,
        Piece::Platform(Platform::Up),
    ] {
        assert!(!editor.fill_selection(refused), "{refused:?}");
    }
    assert_eq!(editor.revision(), 0);
}

#[test]
fn never_fills_with_level_crossings() {
    let mut editor = editor_with(|map| add_straight(map, 0, 0));
    select_area(&mut editor);
    assert!(!editor.fill_selection(Piece::LevelCrossing));
    assert!(!editor.map().track_at(0, 0).unwrap().has_level_crossing());
    let mut map = rail_core::map::RailMap::clone(editor.map());
    let all = area(0, 0, 2, 1);
    assert_eq!(fill_area(&mut map, all, Piece::LevelCrossing), 0);
}

#[test]
fn delete_empties_a_cell_in_one_step() {
    let mut editor = editor_with(|map| {
        add_straight(map, 0, 0);
        map.add_named_location(0, 0);
    });
    let id = track_id(&editor, 0, 0);
    editor.delete_cell(cell(0, 0));
    assert!(editor.map().element_at(0, 0).is_none());
    editor.undo();
    assert_eq!(track_id(&editor, 0, 0), id);
    assert!(editor.map().named_location_at(0, 0).is_some());
}
