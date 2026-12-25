use std::sync::Arc;

use rail_core::{
    elements::Font,
    enums::{ParapetType, Platform},
    map::{AreaValues, MapArea, RailMap, SerializedMap, TextId, pictures::create_picture_image},
    timetable::Cell,
    track::{SignalAspect, Subtype, TrackData, TrackKind, Turn},
};

use crate::{
    Editor,
    heatmap::HeatmapKind,
    naming::NameableKind,
    pieces::{Piece, PieceKind},
    pointer::{Button, Cursor, GridPoint, Pointer, Release},
    tools::{
        Tool,
        direction::DirectionMode,
        section::SectionEdit,
        select::ElementEdit,
        text::{LabelKind, PendingText},
    },
};

pub(crate) fn cell(gx: i32, gy: i32) -> Cell {
    Cell { gx, gy }
}

pub(crate) fn pointer(gx: i32, gy: i32) -> Pointer {
    Pointer {
        button: Button::Primary,
        cell: cell(gx, gy),
        at: GridPoint {
            x: f64::from(gx),
            y: f64::from(gy),
        },
        text: None,
        dragged: false,
    }
}

pub(crate) fn hover(editor: &mut Editor, gx: i32, gy: i32) {
    editor.pointer_move(pointer(gx, gy));
}

fn press(editor: &mut Editor, p: Pointer) {
    editor.pointer_down(p);
    editor.pointer_up(p, Release::Click);
}

pub(crate) fn click(editor: &mut Editor, gx: i32, gy: i32) {
    press(editor, pointer(gx, gy));
}

pub(crate) fn right_click(editor: &mut Editor, gx: i32, gy: i32) {
    press(
        editor,
        Pointer {
            button: Button::Secondary,
            ..pointer(gx, gy)
        },
    );
}

pub(crate) fn drag(editor: &mut Editor, from: (i32, i32), to: (i32, i32)) {
    editor.pointer_down(pointer(from.0, from.1));
    let end = Pointer {
        dragged: true,
        ..pointer(to.0, to.1)
    };
    editor.pointer_move(end);
    editor.pointer_up(end, Release::Drag);
}

pub(crate) fn area(left: i32, bottom: i32, right: i32, top: i32) -> MapArea {
    MapArea {
        left,
        bottom,
        right,
        top,
    }
}

pub(crate) fn subtype(kind: TrackKind, name: &str) -> Subtype {
    Subtype::of(kind, name).unwrap()
}

pub(crate) fn straight() -> Subtype {
    subtype(TrackKind::Straight, "STRAIGHTH")
}

pub(crate) fn piece(kind: TrackKind, name: &str) -> Piece {
    Piece::Track(subtype(kind, name), SignalAspect::FourAspect)
}

pub(crate) fn add(map: &mut RailMap, kind: TrackKind, name: &str, gx: i32, gy: i32) {
    map.add_track(TrackData::new(subtype(kind, name)), gx, gy)
        .unwrap();
}

pub(crate) fn add_straight(map: &mut RailMap, gx: i32, gy: i32) {
    add(map, TrackKind::Straight, "STRAIGHTH", gx, gy);
}

/// Straight track from `from` to `to` on row 0, closed by an exit at each end so it counts as joined.
pub(crate) fn add_line(map: &mut RailMap, from: i32, to: i32) {
    add(map, TrackKind::Exit, "EXITLEFT", from - 1, 0);
    for gx in from..=to {
        add_straight(map, gx, 0);
    }
    add(map, TrackKind::Exit, "EXITRIGHT", to + 1, 0);
}

pub(crate) fn editor_with(build: impl FnOnce(&mut RailMap)) -> Editor {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    build(&mut map);
    Editor::new(Arc::new(map))
}

pub(crate) fn line_editor() -> Editor {
    editor_with(|map| add_line(map, 0, 2))
}

pub(crate) fn saved(editor: &Editor) -> SerializedMap {
    editor.map().to_serialized()
}

pub(crate) fn name_on(editor: &Editor, gx: i32, gy: i32) -> Option<String> {
    let map = editor.map();
    let id = map.track_id_at(gx, gy)?;
    let text = map.name_of(rail_core::map::NamedRef::Track(id))?;
    Some(map.text(text)?.readable_text().to_owned())
}

pub(crate) fn png(
    name: &str,
    seed: u8,
    size: usize,
) -> Arc<rail_core::map::pictures::PictureImage> {
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend(13_u32.to_be_bytes());
    bytes.extend(b"IHDR");
    bytes.extend(16_u32.to_be_bytes());
    bytes.extend(16_u32.to_be_bytes());
    bytes.push(seed);
    bytes.resize(size, 0);
    Arc::new(create_picture_image(name, &bytes).unwrap())
}

fn pick(editor: &mut Editor, piece: Piece) {
    editor.set_tool(Tool::Add);
    editor.choose_piece(piece);
}

fn first_text(editor: &Editor) -> TextId {
    editor.map().texts().next().unwrap().0
}

#[test]
fn a_click_goes_to_the_tool_and_undo_reverses_it() {
    let mut editor = Editor::default();
    pick(&mut editor, piece(TrackKind::Straight, "STRAIGHTH"));
    click(&mut editor, 2, 1);
    assert!(editor.map().has_track_at(2, 1));
    assert_eq!(editor.history().undo_label(), Some("Add straight track"));
    assert_eq!(editor.revision(), 1);
    assert_eq!(editor.report().total, 1);
    editor.undo();
    assert!(!editor.map().has_track_at(2, 1));
    editor.redo();
    assert!(editor.map().has_track_at(2, 1));
    assert_eq!(editor.revision(), 3);
    right_click(&mut editor, 2, 1);
    assert!(!editor.map().has_track_at(2, 1));
}

#[test]
fn a_drag_or_a_cancelled_press_is_not_a_click() {
    let mut editor = Editor::default();
    pick(&mut editor, piece(TrackKind::Straight, "STRAIGHTH"));
    drag(&mut editor, (2, 1), (4, 1));
    editor.pointer_down(pointer(2, 1));
    editor.pointer_up(pointer(2, 1), Release::Cancelled);
    assert_eq!(editor.map().total_track(), 0);
    assert_eq!(editor.revision(), 0);
}

#[test]
fn a_refused_edit_makes_no_step() {
    let mut editor = line_editor();
    pick(&mut editor, piece(TrackKind::Straight, "STRAIGHTV"));
    click(&mut editor, 0, 0);
    pick(&mut editor, Piece::Platform(Platform::Left));
    click(&mut editor, 0, 0);
    pick(&mut editor, Piece::LevelCrossing);
    click(&mut editor, 5, 5);
    right_click(&mut editor, 5, 5);
    assert_eq!(editor.history().undo_label(), None);
    assert_eq!(editor.revision(), 0);
}

#[test]
fn a_read_only_map_is_not_edited() {
    let mut editor = line_editor();
    pick(&mut editor, piece(TrackKind::Straight, "STRAIGHTH"));
    editor.set_editable(false);
    assert_eq!(editor.tool(), Tool::Select);
    assert_eq!(editor.cursor(), Cursor::Arrow);
    editor.set_tool(Tool::Add);
    assert_eq!(editor.tool(), Tool::Select);
    click(&mut editor, 1, 0);
    drag(&mut editor, (0, 0), (2, 0));
    assert_eq!(editor.selected_element, None);
    assert_eq!(editor.selected_area, None);
    editor.set_home(rail_core::map::HomeView {
        left: 0.0,
        bottom: 0.0,
        right: 1.0,
        top: 1.0,
    });
    editor.paste(None);
    editor.delete_cell(cell(1, 0));
    assert!(editor.held.is_none());
    assert_eq!(editor.revision(), 0);
}

#[test]
fn a_press_is_not_finished_on_a_map_made_read_only_during_it() {
    let mut editor = line_editor();
    editor.pointer_down(pointer(0, 0));
    editor.set_editable(false);
    let end = Pointer {
        dragged: true,
        ..pointer(2, 0)
    };
    editor.pointer_move(end);
    editor.pointer_up(end, Release::Drag);
    assert_eq!(editor.selected_area, None);
}

#[test]
fn an_edit_and_history_are_refused_while_read_only() {
    let mut editor = Editor::default();
    pick(&mut editor, piece(TrackKind::Straight, "STRAIGHTH"));
    click(&mut editor, 0, 0);
    editor.set_editable(false);
    editor.undo();
    assert!(editor.map().has_track_at(0, 0));
    editor.set_editable(true);
    editor.undo();
    assert!(!editor.map().has_track_at(0, 0));
}

#[test]
fn the_cursor_follows_the_tool() {
    let mut editor = line_editor();
    editor.set_tool(Tool::Add);
    assert_eq!(editor.cursor(), Cursor::Arrow);
    editor.choose_piece(piece(TrackKind::Straight, "STRAIGHTH"));
    assert_eq!(editor.cursor(), Cursor::Crosshair);
    for tool in [Tool::Link, Tool::Section, Tool::Direction] {
        editor.set_tool(tool);
        assert_eq!(editor.cursor(), Cursor::Pointer);
    }
    editor.set_tool(Tool::Text);
    assert_eq!(editor.cursor(), Cursor::Text);
}

#[test]
fn taking_a_tool_gives_up_what_was_half_done() {
    let mut editor = line_editor();
    pick(&mut editor, piece(TrackKind::Signal, "SIGNALLEFT"));
    editor.choose_aspect(SignalAspect::TwoAspect);
    editor.set_tool(Tool::Add);
    assert!(editor.piece.is_some(), "the same tool keeps its palette");
    editor.set_tool(Tool::Text);
    assert_eq!(editor.piece, None);
    assert_eq!(editor.palette, None);

    editor.set_tool(Tool::Select);
    click(&mut editor, 1, 0);
    editor.set_tool(Tool::Select);
    assert_eq!(editor.selected_element, None);
    drag(&mut editor, (0, 0), (2, 0));
    editor.cut_selection();
    editor.set_tool(Tool::Select);
    assert!(editor.held.is_none());
    assert_eq!(editor.selected_area, None);

    editor.set_tool(Tool::Direction);
    editor.set_direction_mode(DirectionMode::Erase);
    click(&mut editor, 0, 0);
    editor.set_tool(Tool::Direction);
    assert_eq!(editor.direction.mode, DirectionMode::Set);
    assert_eq!(editor.direction.start, None);

    editor.set_tool(Tool::Section);
    editor.toggle_heatmap(HeatmapKind::ALL[0]);
    click(&mut editor, 0, 0);
    editor.set_tool(Tool::Section);
    assert_eq!(editor.section.start, None);
    assert!(editor.heatmap.is_some());
    editor.set_tool(Tool::Select);
    assert_eq!(editor.heatmap, None);
}

#[test]
fn a_chosen_signal_takes_the_aspect() {
    let mut editor = Editor::default();
    editor.set_tool(Tool::Add);
    editor.choose_kind(Some(PieceKind::Track(TrackKind::Signal)));
    editor.choose_aspect(SignalAspect::TwoAspect);
    editor.choose_piece(piece(TrackKind::Signal, "SIGNALLEFT"));
    click(&mut editor, 0, 0);
    assert_eq!(
        editor.map().track_at(0, 0).unwrap().aspect(),
        Some(SignalAspect::TwoAspect.value())
    );
    editor.choose_kind(Some(PieceKind::Track(TrackKind::Signal)));
    assert_eq!(editor.aspect, SignalAspect::FourAspect);
    assert_eq!(editor.piece, None);
}

#[test]
fn every_kind_of_edit_is_undone_and_done_again() {
    let mut editor = editor_with(|map| add_line(map, 0, 6));
    let mut states = vec![saved(&editor)];
    let mut step = |editor: &mut Editor, label: &str| {
        assert_eq!(editor.history().undo_label(), Some(label));
        states.push(saved(editor));
    };

    pick(&mut editor, Piece::Platform(Platform::Up));
    click(&mut editor, 0, 0);
    step(&mut editor, "Add platform");
    pick(&mut editor, Piece::LevelCrossing);
    click(&mut editor, 5, 0);
    step(&mut editor, "Add level crossing");
    pick(&mut editor, Piece::Concourse);
    click(&mut editor, 0, 1);
    step(&mut editor, "Add concourse");
    pick(&mut editor, Piece::NamedLocation);
    click(&mut editor, 3, 0);
    step(&mut editor, "Add named location");
    pick(&mut editor, Piece::Parapet(ParapetType::Parapet1));
    click(&mut editor, 8, 8);
    step(&mut editor, "Add parapet");
    right_click(&mut editor, 5, 0);
    step(&mut editor, "Remove level crossing");
    right_click(&mut editor, 0, 0);
    step(&mut editor, "Remove platform");
    right_click(&mut editor, 8, 8);
    step(&mut editor, "Delete element");

    editor.set_tool(Tool::Text);
    editor.place_text(
        GridPoint { x: 2.0, y: 4.0 },
        "Hello",
        Font::new("Arial", 12.0),
    );
    step(&mut editor, "Add text");
    let label = first_text(&editor);
    let labelled = Pointer {
        text: Some(label),
        ..pointer(2, 4)
    };
    editor.pointer_down(labelled);
    let dragged = Pointer {
        dragged: true,
        ..pointer(3, 4)
    };
    editor.pointer_move(dragged);
    editor.pointer_up(dragged, Release::Drag);
    step(&mut editor, "Move text");
    editor.update_text(label, "Bye", None);
    step(&mut editor, "Edit text");
    editor.update_text(label, "", None);
    step(&mut editor, "Delete text");
    editor.name_element(cell(3, 0), "Alton", NameableKind::NamedLocation);
    step(&mut editor, "Name element");
    editor.name_element(cell(3, 0), "", NameableKind::NamedLocation);
    step(&mut editor, "Remove name");

    editor.set_label_kind(LabelKind::Picture);
    editor.set_picture(Some(png("station", 0, 34)));
    click(&mut editor, 2, 6);
    step(&mut editor, "Add picture");
    drag(&mut editor, (2, 6), (4, 6));
    step(&mut editor, "Move picture");
    right_click(&mut editor, 4, 6);
    step(&mut editor, "Delete picture");

    editor.set_tool(Tool::Section);
    click(&mut editor, 0, 0);
    click(&mut editor, 2, 0);
    editor.apply_section_edit(SectionEdit {
        main_speed: 80.0,
        main_length: 50.0,
        secondary_speed: None,
        secondary_length: None,
    });
    step(&mut editor, "Change speed & length");
    editor.restore_section();
    step(&mut editor, "Restore section defaults");
    editor.apply_section_edit(SectionEdit {
        main_speed: 70.0,
        main_length: 50.0,
        secondary_speed: None,
        secondary_length: None,
    });
    step(&mut editor, "Change speed & length");
    editor.restore_all_defaults();
    step(&mut editor, "Restore all defaults");

    editor.set_tool(Tool::Direction);
    click(&mut editor, 0, 0);
    click(&mut editor, 6, 0);
    step(&mut editor, "Set directions");
    right_click(&mut editor, 1, 0);
    step(&mut editor, "Clear directions");
    editor.set_direction_mode(DirectionMode::Erase);
    click(&mut editor, 2, 0);
    click(&mut editor, 6, 0);
    step(&mut editor, "Erase directions");

    editor.set_tool(Tool::Select);
    click(&mut editor, 1, 0);
    editor.apply_element_edit(ElementEdit {
        speed_and_length: Some(SectionEdit {
            main_speed: 30.0,
            main_length: 20.0,
            secondary_speed: None,
            secondary_length: None,
        }),
        name: None,
        aspect: None,
    });
    step(&mut editor, "Edit element");
    editor.delete_selection();
    step(&mut editor, "Delete element");
    drag(&mut editor, (0, 0), (2, 1));
    assert!(editor.fill_selection(Piece::Concourse));
    step(&mut editor, "Fill area");
    editor.apply_area_values(AreaValues {
        speed: Some(20.0),
        length: None,
    });
    step(&mut editor, "Change speed & length");
    editor.delete_selection();
    step(&mut editor, "Delete area");
    drag(&mut editor, (4, 0), (6, 0));
    editor.allow_both_directions();
    assert_eq!(editor.history().undo_label(), Some("Delete area"));
    editor.turn_selection(Turn::Mirror);
    step(&mut editor, "Turn area");
    editor.copy_selection();
    click(&mut editor, 20, 20);
    step(&mut editor, "Paste area");
    drag(&mut editor, (20, 20), (22, 20));
    editor.cut_selection();
    hover(&mut editor, 30, 30);
    click(&mut editor, 30, 30);
    step(&mut editor, "Move area");
    editor.set_home(rail_core::map::HomeView {
        left: 1.0,
        bottom: 2.0,
        right: 3.0,
        top: 4.0,
    });
    step(&mut editor, "Set home view");

    for wanted in states.iter().rev().skip(1) {
        editor.undo();
        assert_eq!(&saved(&editor), wanted);
    }
    assert_eq!(editor.history().undo_label(), None);
    for wanted in states.iter().skip(1) {
        editor.redo();
        assert_eq!(&saved(&editor), wanted);
    }
    assert_eq!(editor.history().redo_label(), None);
}

#[test]
fn a_pairing_of_portals_is_undone_and_done_again() {
    let mut editor = editor_with(|map| {
        add(map, TrackKind::Linked, "LINKLEFT", 0, 10);
        add(map, TrackKind::Linked, "LINKRIGHT", 5, 10);
    });
    let before = saved(&editor);
    editor.set_tool(Tool::Link);
    click(&mut editor, 0, 10);
    assert_eq!(
        editor.history().undo_label(),
        None,
        "the first pick is no edit"
    );
    click(&mut editor, 5, 10);
    assert_eq!(editor.history().undo_label(), Some("Link portals"));
    let after = saved(&editor);
    editor.undo();
    assert_eq!(saved(&editor), before);
    editor.redo();
    assert_eq!(saved(&editor), after);
}

#[test]
fn allowing_both_directions_shows_the_arrows() {
    let mut editor = line_editor();
    drag(&mut editor, (-1, 0), (3, 0));
    editor.allow_both_directions();
    assert_eq!(editor.history().undo_label(), Some("Allow both directions"));
    assert!(editor.show_directions);

    let mut broken = editor_with(|map| add_straight(map, 0, 0));
    drag(&mut broken, (0, 0), (1, 0));
    broken.allow_both_directions();
    assert_eq!(broken.history().undo_label(), None);
    assert!(!broken.show_directions);
}

#[test]
fn loading_replaces_the_map_and_clears_what_named_the_old_one() {
    let mut editor = Editor::default();
    pick(&mut editor, piece(TrackKind::Straight, "STRAIGHTH"));
    click(&mut editor, 2, 1);
    let first = Arc::new(RailMap::clone(editor.map()));
    click(&mut editor, 3, 1);
    let before = editor.revision();
    editor.load(Arc::clone(&first));
    assert!(editor.map().has_track_at(2, 1) && !editor.map().has_track_at(3, 1));
    assert_eq!(editor.history().undo_label(), None);
    assert_eq!(editor.history().redo_label(), None);
    assert!(editor.revision() > before);
    assert_eq!(editor.tool(), Tool::Add);
    assert!(editor.piece.is_some());

    editor.set_tool(Tool::Select);
    click(&mut editor, 2, 1);
    editor.load(Arc::clone(&first));
    assert_eq!(editor.selected_element, None);
    drag(&mut editor, (2, 1), (3, 1));
    editor.copy_selection();
    editor.load(Arc::clone(&first));
    assert!(editor.held.is_none());
    assert_eq!(editor.selected_area, None);
    editor.paste(None);
    assert!(editor.held.is_some(), "what was copied can still be pasted");

    editor.set_tool(Tool::Text);
    editor.set_label_kind(LabelKind::Picture);
    editor.set_picture(Some(png("station", 0, 34)));
    editor.load(first);
    assert!(editor.label.picture.is_none());
    assert_eq!(editor.label.kind, LabelKind::Picture);
}

#[test]
fn a_new_railway_has_the_unit_grid() {
    let mut old = RailMap::new();
    old.set_image_size(16.0);
    let mut editor = Editor::new(Arc::new(old.clone()));
    assert_eq!(editor.map().image_size(), 1.0);
    editor.load(Arc::new(old));
    assert_eq!(editor.map().image_size(), 1.0);
}

#[test]
fn the_direction_tool_needs_joined_track() {
    let mut apart = editor_with(|map| add_straight(map, 0, 0));
    apart.set_tool(Tool::Direction);
    assert_eq!(apart.tool(), Tool::Select);

    let mut editor = line_editor();
    editor.set_tool(Tool::Direction);
    assert_eq!(editor.tool(), Tool::Direction);
    editor.commit("Delete element", |map| map.delete_element(1, 0));
    assert_eq!(editor.tool(), Tool::Select);

    editor.set_tool(Tool::Direction);
    assert_eq!(editor.tool(), Tool::Select);
    editor.undo();
    editor.set_tool(Tool::Direction);
    editor.redo();
    assert_eq!(editor.tool(), Tool::Select);

    editor.undo();
    editor.set_tool(Tool::Direction);
    editor.load(Arc::new(RailMap::clone(apart.map())));
    assert_eq!(editor.tool(), Tool::Select);
}

#[test]
fn escape_closes_a_dialog_alone() {
    let mut editor = line_editor();
    editor.set_tool(Tool::Text);
    click(&mut editor, 1, 5);
    assert!(matches!(editor.label.pending, Some(PendingText::Place(_))));
    assert!(editor.escape());
    assert_eq!(editor.label.pending, None);
    assert_eq!(editor.tool(), Tool::Text);
    editor.label.pending_name = Some((cell(0, 0), NameableKind::Platform));
    assert!(editor.escape());
    assert_eq!(editor.label.pending_name, None);
    assert_eq!(editor.tool(), Tool::Text);
}

#[test]
fn escape_backs_out_of_one_thing_at_a_time() {
    let mut editor = line_editor();
    assert!(!editor.escape());

    drag(&mut editor, (0, 0), (2, 0));
    editor.copy_selection();
    assert!(editor.escape());
    assert!(editor.held.is_none());
    assert!(editor.selected_area.is_some(), "it stays for another try");
    assert!(editor.escape());
    assert_eq!(editor.selected_area, None);
    click(&mut editor, 1, 0);
    assert!(editor.escape());
    assert_eq!(editor.selected_element, None);

    editor.set_tool(Tool::Text);
    editor.set_label_kind(LabelKind::Picture);
    editor.set_picture(Some(png("station", 0, 34)));
    assert!(editor.escape());
    assert!(editor.label.picture.is_none());
    assert_eq!(editor.tool(), Tool::Text);
    assert!(editor.escape());
    assert_eq!(editor.tool(), Tool::Select);

    editor.set_tool(Tool::Section);
    click(&mut editor, 0, 0);
    assert!(editor.escape());
    assert_eq!(editor.section.start, None);
    assert_eq!(editor.tool(), Tool::Section);

    editor.set_tool(Tool::Direction);
    click(&mut editor, 0, 0);
    assert!(editor.escape());
    assert_eq!(editor.direction.start, None);
    assert_eq!(editor.tool(), Tool::Direction);

    editor.set_tool(Tool::Add);
    editor.choose_piece(Piece::Concourse);
    assert!(editor.escape());
    assert_eq!(editor.palette, None);
    assert_eq!(editor.tool(), Tool::Add);
    assert!(editor.escape());
    assert_eq!(editor.tool(), Tool::Select);
    assert!(!editor.escape());
}

#[test]
fn escape_in_the_middle_of_a_drag_does_not_bring_the_area_back() {
    let mut editor = line_editor();
    editor.pointer_down(pointer(0, 0));
    let moved = |gx| Pointer {
        dragged: true,
        ..pointer(gx, 0)
    };
    assert!(editor.pointer_move(moved(2)));
    assert!(editor.escape());
    assert!(!editor.pointer_move(moved(3)));
    assert_eq!(editor.selected_area, None);
}
