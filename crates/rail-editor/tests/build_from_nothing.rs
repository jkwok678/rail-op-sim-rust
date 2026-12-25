//! Railways made and changed with nothing but what a person can do to the editor.

#![cfg(test)]

use std::{path::Path, sync::Arc};

use rail_core::{
    elements::Font,
    enums::{ParapetType, Platform},
    map::{AreaValues, MapPiece, RailMap, SerializedMap},
    timetable::Cell,
    track::{SignalAspect, Subtype, TrackKind, Turn},
};
use rail_editor::{
    Editor,
    heatmap::HeatmapKind,
    pieces::{Piece, PieceKind},
    pointer::{Button, GridPoint, Pointer, Release},
    tools::{
        Tool, direction::DirectionMode, section::SectionEdit, select::ElementEdit,
        text::PendingText,
    },
};

fn pointer(x: i32, y: i32) -> Pointer {
    Pointer {
        button: Button::Primary,
        cell: Cell { gx: x, gy: y },
        at: GridPoint {
            x: f64::from(x),
            y: f64::from(y),
        },
        text: None,
        dragged: false,
    }
}

fn click_with(editor: &mut Editor, p: Pointer) {
    editor.pointer_move(p);
    editor.pointer_down(p);
    editor.pointer_up(p, Release::Click);
}

fn click(editor: &mut Editor, x: i32, y: i32) {
    click_with(editor, pointer(x, y));
}

fn track(kind: TrackKind, name: &str, aspect: SignalAspect) -> Piece {
    Piece::Track(Subtype::of(kind, name).unwrap(), aspect)
}

fn place(editor: &mut Editor, piece: Piece, row: i32, columns: &[i32]) {
    if editor.tool() != Tool::Add {
        editor.set_tool(Tool::Add);
    }
    if let Piece::Track(_, aspect) = piece {
        editor.choose_aspect(aspect);
    }
    editor.choose_piece(piece);
    for &x in columns {
        click(editor, x, row);
    }
}

fn exit(editor: &mut Editor, name: &str, x: i32, row: i32) {
    let piece = track(TrackKind::Exit, name, SignalAspect::FourAspect);
    place(editor, piece, row, &[x]);
}

fn straights(editor: &mut Editor, row: i32, columns: &[i32]) {
    let piece = track(TrackKind::Straight, "STRAIGHTH", SignalAspect::FourAspect);
    place(editor, piece, row, columns);
}

/// Names through the text tool's click and the dialog it opens.
fn name(editor: &mut Editor, x: i32, name: &str) {
    editor.set_tool(Tool::Text);
    click(editor, x, 0);
    let (cell, kind) = editor.label.pending_name.expect("the name dialog");
    editor.name_element(cell, name, kind);
}

fn label(editor: &mut Editor, x: f64, y: f64, content: &str) {
    editor.set_tool(Tool::Text);
    let p = Pointer {
        at: GridPoint { x, y },
        ..pointer((x + 0.5).floor() as i32, (y + 0.5).floor() as i32)
    };
    click_with(editor, p);
    let Some(PendingText::Place(at)) = editor.label.pending else {
        panic!("no text dialog");
    };
    editor.place_text(at, content, Font::new("sans-serif", 12.0));
}

fn direct(editor: &mut Editor, from: (i32, i32), to: (i32, i32)) {
    editor.set_tool(Tool::Direction);
    assert_eq!(editor.tool(), Tool::Direction, "the line must be joined");
    click(editor, from.0, from.1);
    click(editor, to.0, to.1);
}

fn saved(editor: &Editor) -> SerializedMap {
    editor.map().to_serialized()
}

fn empty() -> SerializedMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    map.to_serialized()
}

/// Undoes everything to an empty map and does it all again.
fn there_and_back(editor: &mut Editor) {
    let finished = saved(editor);
    while editor.history().undo_label().is_some() {
        editor.undo();
    }
    assert_eq!(saved(editor), empty());
    assert_eq!(editor.report().total, 0);
    while editor.history().redo_label().is_some() {
        editor.redo();
    }
    assert_eq!(saved(editor), finished);
}

/// The line of the build lesson: exit, straight, signal, four of station with
/// two platforms, signal, straight, exit.
#[test]
fn the_lessons_line_is_built_from_nothing() {
    let mut editor = Editor::default();
    assert_eq!(saved(&editor), empty());
    let signal = track(TrackKind::Signal, "SIGNALRIGHT", SignalAspect::FourAspect);

    exit(&mut editor, "EXITLEFT", 0, 0);
    straights(&mut editor, 0, &[1]);
    place(&mut editor, signal, 0, &[2]);
    straights(&mut editor, 0, &[3, 4, 5, 6]);
    place(&mut editor, signal, 0, &[7]);
    straights(&mut editor, 0, &[8]);
    exit(&mut editor, "EXITRIGHT", 9, 0);
    assert!(editor.report().connected && !editor.report().complete);
    place(&mut editor, Piece::Platform(Platform::Up), 0, &[4, 5]);
    name(&mut editor, 4, "Elmfield");

    editor.set_tool(Tool::Section);
    click(&mut editor, 0, 0);
    click(&mut editor, 9, 0);
    assert_eq!(editor.section.cells.len(), 10);
    editor.apply_section_edit(SectionEdit {
        main_speed: 100.0,
        main_length: 100.0,
        secondary_speed: None,
        secondary_length: None,
    });
    editor.clear_section();
    direct(&mut editor, (0, 0), (9, 0));
    editor.set_tool(Tool::Select);

    assert!(editor.report().complete, "{:?}", editor.report());
    let map = editor.map();
    assert_eq!(map.total_track(), 10);
    let kinds: Vec<_> = (0..10)
        .map(|x| map.track_at(x, 0).unwrap().kind())
        .collect();
    use TrackKind::{Exit, Signal, Straight};
    assert_eq!(
        kinds,
        [
            Exit, Straight, Signal, Straight, Straight, Straight, Straight, Signal, Straight, Exit
        ]
    );
    let file = saved(&editor);
    for track in &file.tracks {
        assert_eq!((track.y, track.main_speed), (0, 100.0));
        // why: every piece may be run to the east, which the lesson calls running east.
        let directions = track.preferred_directions.as_ref().unwrap();
        assert!(directions.iter().any(|leg| leg.exit == 5), "{track:?}");
    }
    let platforms: Vec<i32> = (0..10)
        .filter(|&x| map.track_at(x, 0).unwrap().has_platform())
        .collect();
    assert_eq!(platforms, [4, 5]);
    for x in [4, 5] {
        let text = map.name_of(rail_core::map::NamedRef::Track(
            map.track_id_at(x, 0).unwrap(),
        ));
        assert_eq!(map.text(text.unwrap()).unwrap().readable_text(), "Elmfield");
    }
    assert_eq!(file.texts.len(), 1);

    there_and_back(&mut editor);
}

/// The railway of the operating tutorial, made by hand and matching its file.
#[test]
fn the_tutorial_scenario_is_built_from_nothing() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/tutorial/railway.yaml");
    let wanted = RailMap::from_yaml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let aspect = SignalAspect::ALL
        .into_iter()
        .find(|aspect| aspect.value() == 3)
        .unwrap();

    let mut editor = Editor::default();
    exit(&mut editor, "EXITLEFT", 0, 0);
    exit(&mut editor, "EXITRIGHT", 15, 0);
    straights(&mut editor, 0, &[1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 13, 14]);
    place(
        &mut editor,
        track(TrackKind::Signal, "SIGNALRIGHT", aspect),
        0,
        &[4, 12],
    );
    place(&mut editor, Piece::Platform(Platform::Up), 0, &[8, 9, 10]);
    name(&mut editor, 8, "Elmfield");
    label(&mut editor, -0.4, 1.0, "West");
    label(&mut editor, 3.0, -1.0, "Signal 1");
    label(&mut editor, 11.0, -1.0, "Signal 2");
    label(&mut editor, 13.9, 1.0, "East");
    direct(&mut editor, (0, 0), (15, 0));
    assert!(editor.report().complete);

    let mut built = saved(&editor);
    let mut wanted = wanted.to_serialized();
    // why: the file lists its labels in the order they were once typed, puts the
    // station's name where someone dragged it, and draws it in another font.
    for file in [&mut built, &mut wanted] {
        let named = file.texts.first().unwrap().readable_text.clone();
        assert_eq!(named, "Elmfield");
        file.texts
            .sort_by(|a, b| a.readable_text.cmp(&b.readable_text));
        for text in &mut file.texts {
            if text.readable_text == named {
                (text.x, text.y) = (0.0, 0.0);
                text.font = Font::new("sans-serif", 12.0);
            }
        }
    }
    for track in built.tracks.iter().chain(&wanted.tracks) {
        assert!(track.text_index.is_none() || (8..=10).contains(&track.x));
    }
    for track in built.tracks.iter_mut().chain(&mut wanted.tracks) {
        track.text_index = track.text_index.map(|_| 0);
    }
    assert_eq!(built, wanted);
    there_and_back(&mut editor);
}

#[test]
fn two_stretches_are_joined_by_a_link() {
    let mut editor = Editor::default();
    let linked = |name| track(TrackKind::Linked, name, SignalAspect::FourAspect);
    exit(&mut editor, "EXITLEFT", 0, 0);
    straights(&mut editor, 0, &[1]);
    place(&mut editor, linked("LINKRIGHT"), 0, &[2]);
    place(&mut editor, linked("LINKLEFT"), 4, &[10]);
    straights(&mut editor, 4, &[11]);
    exit(&mut editor, "EXITRIGHT", 12, 4);
    assert!(!editor.report().connected);
    editor.set_tool(Tool::Direction);
    assert_ne!(editor.tool(), Tool::Direction);

    editor.set_tool(Tool::Link);
    click(&mut editor, 2, 0);
    click(&mut editor, 10, 4);
    assert!(editor.report().connected, "{:?}", editor.report());
    direct(&mut editor, (0, 0), (12, 4));
    assert!(editor.report().complete, "{:?}", editor.report());
    there_and_back(&mut editor);
}

/// xorshift, so that a run that fails can be run again.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn chance(&mut self, of: usize) -> bool {
        self.below(of) == 0
    }
}

fn pieces() -> Vec<Piece> {
    let mut pieces = vec![
        Piece::NamedLocation,
        Piece::Concourse,
        Piece::Parapet(ParapetType::ALL[0]),
        Piece::Platform(Platform::Up),
        Piece::Platform(Platform::Left),
        Piece::LevelCrossing,
    ];
    for kind in TrackKind::ALL {
        for subtype in Subtype::of_kind(*kind) {
            pieces.push(Piece::Track(subtype, SignalAspect::ThreeAspect));
        }
    }
    pieces
}

struct Run {
    editor: Editor,
    random: Random,
    pieces: Vec<Piece>,
    /// Cells something was once on, where most things are done.
    places: Vec<Cell>,
    clipboard: Option<MapPiece>,
}

impl Run {
    fn cell(&mut self) -> Cell {
        let near = self.random.pick(&self.places);
        let mut step = || self.random.below(5) as i32 - 2;
        Cell {
            gx: near.gx + step(),
            gy: near.gy + step(),
        }
    }

    fn pointer(&mut self) -> Pointer {
        let Cell { gx, gy } = self.cell();
        let texts: Vec<_> = self.editor.map().texts().map(|(id, _)| id).collect();
        let text = (!texts.is_empty() && self.random.chance(12)).then(|| self.random.pick(&texts));
        let button = if self.random.chance(6) {
            Button::Secondary
        } else {
            Button::Primary
        };
        Pointer {
            button,
            text,
            ..pointer(gx, gy)
        }
    }

    fn gesture(&mut self) {
        let start = self.pointer();
        self.editor.pointer_move(start);
        self.editor.pointer_down(start);
        if self.random.chance(4) {
            let mut end = self.pointer();
            // why: a drag stays near where it began, or every area would be the whole map.
            end.cell = Cell {
                gx: start.cell.gx + self.random.below(9) as i32 - 4,
                gy: start.cell.gy + self.random.below(9) as i32 - 4,
            };
            end.at = GridPoint {
                x: f64::from(end.cell.gx),
                y: f64::from(end.cell.gy),
            };
            end.button = start.button;
            end.dragged = true;
            self.editor.pointer_move(end);
            let how = self
                .random
                .pick(&[Release::Drag, Release::Drag, Release::Cancelled]);
            self.editor.pointer_up(end, how);
        } else {
            self.editor.pointer_up(start, Release::Click);
        }
    }

    fn dialogs(&mut self) {
        let content = self.random.pick(&["Elmfield", "Upton", "  ", "A\nB", "Ω"]);
        let font = Font::new("sans-serif", 12.0);
        match self.editor.label.pending {
            Some(PendingText::Place(at)) => self.editor.place_text(at, content, font),
            Some(PendingText::Edit(id)) => self.editor.update_text(id, content, Some(font)),
            None => {}
        }
        if let Some((cell, kind)) = self.editor.label.pending_name {
            self.editor.name_element(cell, content, kind);
        }
    }

    fn command(&mut self) {
        let speed = self.random.pick(&[40.0, 100.0, 200.0]);
        let section = SectionEdit {
            main_speed: speed,
            main_length: self.random.pick(&[50.0, 100.0]),
            secondary_speed: self.random.chance(2).then_some(speed),
            secondary_length: None,
        };
        match self.random.below(28) {
            0 | 1 => {
                let tool = self.random.pick(&Tool::ALL);
                self.editor.set_tool(tool);
            }
            2 => {
                let piece = self.random.pick(&self.pieces);
                self.editor.set_tool(Tool::Add);
                self.editor.choose_piece(piece);
            }
            3 => {
                let cut = self.editor.cut_selection();
                self.clipboard = cut.or(self.clipboard.take());
            }
            4 => {
                let copied = self.editor.copy_selection();
                self.clipboard = copied.or(self.clipboard.take());
            }
            5 => {
                let from = self.random.chance(3).then(|| self.clipboard.clone());
                self.editor.paste(from.flatten());
            }
            6 => {
                let turn = self.random.pick(Turn::ALL);
                self.editor.turn_selection(turn);
            }
            7 => self.editor.delete_selection(),
            8 | 9 => self.editor.undo(),
            10 => self.editor.redo(),
            11 | 12 => {
                self.editor.escape();
            }
            13 => self.editor.apply_section_edit(section),
            14 => self.editor.restore_section(),
            15 if self.random.chance(8) => self.editor.restore_all_defaults(),
            16 => {
                let mode = self
                    .random
                    .pick(&[DirectionMode::Set, DirectionMode::Erase]);
                self.editor.set_direction_mode(mode);
            }
            17 => {
                let piece = self.random.pick(&self.pieces);
                self.editor.fill_selection(piece);
            }
            18 => self.editor.apply_area_values(AreaValues {
                speed: Some(speed),
                length: None,
            }),
            19 => self.editor.allow_both_directions(),
            20 => self.editor.apply_element_edit(ElementEdit {
                speed_and_length: Some(section),
                name: self.random.chance(2).then(|| "Upton".to_owned()),
                aspect: Some(self.random.pick(&SignalAspect::ALL)),
            }),
            21 => self.editor.pointer_left(),
            22 => {
                let kind = self.random.chance(2).then_some(PieceKind::Platform);
                self.editor.choose_kind(kind);
            }
            23 => self.editor.toggle_heatmap(HeatmapKind::Speed),
            24 => {
                // why: an area larger than any one drag, somewhere on the railway.
                let at = self.cell();
                self.editor.set_tool(Tool::Select);
                self.editor.pointer_down(pointer(at.gx, at.gy));
                let end = Pointer {
                    dragged: true,
                    ..pointer(at.gx + 8, at.gy - 5)
                };
                self.editor.pointer_move(end);
                self.editor.pointer_up(end, Release::Drag);
            }
            _ => {
                let _ = self.editor.standing_marks();
                let _ = self.editor.gesture_marks();
                let _ = self.editor.cursor();
            }
        }
    }
}

#[test]
fn a_long_random_session_over_a_real_railway_can_all_be_undone() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-data/Lea Valley.railway.yaml");
    let map = Arc::new(RailMap::from_yaml(&std::fs::read_to_string(path).unwrap()).unwrap());
    let places = map
        .tracks()
        .map(|(_, t)| Cell { gx: t.x, gy: t.y })
        .collect();
    let mut run = Run {
        editor: Editor::new(map),
        random: Random(0x9e37_79b9_7f4a_7c15),
        pieces: pieces(),
        places,
        clipboard: None,
    };
    // why: the history holds a hundred steps, so it is emptied by undoing before it fills.
    const COMMITS: usize = 90;
    const EVENTS: usize = 6000;
    let mut events = 0;
    let mut rounds = 0;
    let mut total = 0;
    while events < EVENTS {
        rounds += 1;
        let start = saved(&run.editor);
        let mut before = start.clone();
        let mut commits = 0;
        while commits < COMMITS && events < EVENTS {
            events += 1;
            let revision = run.editor.revision();
            let undoable = run.editor.history().undo_label().map(str::to_owned);
            match run.random.below(5) {
                0 | 1 => run.gesture(),
                2 => {
                    let p = run.pointer();
                    run.editor.pointer_move(p);
                }
                _ => run.command(),
            }
            run.dialogs();
            let after = saved(&run.editor);
            let moved = run.editor.revision() != revision;
            assert_eq!(
                moved,
                after != before,
                "event {events}: revision {} and map {} ({:?} -> {:?})",
                if moved { "moved" } else { "stayed" },
                if after == before { "stayed" } else { "moved" },
                undoable,
                run.editor.history().undo_label(),
            );
            if moved {
                commits += 1;
                total += 1;
                before = after;
            }
            if events % 100 == 0 {
                let loaded = RailMap::from_serialized(&before)
                    .unwrap_or_else(|error| panic!("event {events}: {error}"));
                assert_eq!(loaded.to_serialized(), before, "event {events}");
            }
        }
        let end = saved(&run.editor);
        let loaded = RailMap::from_serialized(&end)
            .unwrap_or_else(|error| panic!("round {rounds}: {error}"));
        assert_eq!(loaded.to_serialized(), end, "round {rounds}");
        // why: what was undone and not done again is dropped from what redo must reach.
        let mut redone = 0;
        while run.editor.history().redo_label().is_some() {
            run.editor.redo();
            redone += 1;
        }
        let top = saved(&run.editor);
        while run.editor.history().undo_label().is_some() {
            run.editor.undo();
        }
        assert_eq!(saved(&run.editor), start, "round {rounds}, {redone} redone");
        while run.editor.history().redo_label().is_some() {
            run.editor.redo();
        }
        assert_eq!(saved(&run.editor), top, "round {rounds}");
        // why: the next round starts from this one's end, with a history of its own.
        let map = Arc::clone(run.editor.map());
        run.editor.load(map);
    }
    println!("{events} events, {total} changes, {rounds} rounds");
    assert!(total > 500, "{total}");
}
