use std::sync::Arc;

use rail_core::{
    enums::{ExitType, LinkedType, StraightType},
    map::RailMap,
    timetable::Cell,
    track::{Subtype, TRACK_COLOR_BOTH, TRACK_COLOR_LENGTH, TRACK_COLOR_SPEED, TrackData},
};

use super::*;
use crate::{
    pointer::{Button, GridPoint, Pointer, Release},
    tools::Tool,
};

pub(crate) fn cell(gx: i32, gy: i32) -> Cell {
    Cell { gx, gy }
}

pub(crate) fn add(map: &mut RailMap, subtype: Subtype, x: i32, y: i32) {
    map.add_track(TrackData::new(subtype), x, y).unwrap();
}

pub(crate) fn empty_map() -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    map
}

/// Straights from `x0` to `x1` along row 0, with an exit at each end.
pub(crate) fn line(x0: i32, x1: i32) -> RailMap {
    let mut map = empty_map();
    add(&mut map, Subtype::Exit(ExitType::ExitLeft), x0 - 1, 0);
    for x in x0..=x1 {
        add(&mut map, Subtype::Straight(StraightType::StraightH), x, 0);
    }
    add(&mut map, Subtype::Exit(ExitType::ExitRight), x1 + 1, 0);
    map
}

pub(crate) fn editor(map: RailMap, tool: Tool) -> Editor {
    let mut editor = Editor::new(Arc::new(map));
    editor.set_tool(tool);
    editor
}

pub(crate) fn at_point(x: f64, y: f64) -> Pointer {
    Pointer {
        button: Button::Primary,
        cell: cell((x + 0.5).floor() as i32, (y + 0.5).floor() as i32),
        at: GridPoint { x, y },
        text: None,
        dragged: false,
    }
}

pub(crate) fn at(gx: i32, gy: i32) -> Pointer {
    at_point(f64::from(gx), f64::from(gy))
}

pub(crate) fn click(editor: &mut Editor, p: Pointer) {
    editor.pointer_down(p);
    editor.pointer_up(p, Release::Click);
}

pub(crate) fn right_click(editor: &mut Editor, p: Pointer) {
    click(
        editor,
        Pointer {
            button: Button::Secondary,
            ..p
        },
    );
}

pub(crate) fn steps(editor: &Editor) -> Vec<String> {
    let mut editor = editor.clone();
    let mut labels = Vec::new();
    while let Some(label) = editor.history().undo_label() {
        labels.insert(0, label.to_string());
        editor.undo();
    }
    labels
}

#[test]
fn links_are_marked_paired_or_not_and_only_while_shown() {
    let mut map = empty_map();
    for (subtype, x) in [
        (LinkedType::LinkLeft, 0),
        (LinkedType::LinkRight, 5),
        (LinkedType::LinkLeft, 9),
    ] {
        add(&mut map, Subtype::Linked(subtype), x, 0);
    }
    let a = map.track_id_at(0, 0).unwrap();
    let b = map.track_id_at(5, 0).unwrap();
    map.connect_linked_tracks(a, b);

    let mut shown = editor(map, Tool::Select);
    assert_eq!(shown.standing_marks(), StandingMarks::default());

    shown.show_link_highlights = true;
    let marks = shown.standing_marks();
    assert_eq!(
        marks.links,
        [
            (cell(0, 0), STATE_OK_COLOUR),
            (cell(5, 0), STATE_OK_COLOUR),
            (cell(9, 0), STATE_INCOMPLETE_COLOUR),
        ]
    );
    assert_eq!(marks.link_lines, [(cell(0, 0), cell(5, 0))]);
}

#[test]
fn two_way_legs_are_drawn_after_one_way_ones() {
    let mut map = line(0, 2);
    let first = map.track_id_at(0, 0).unwrap();
    let second = map.track_id_at(1, 0).unwrap();
    map.add_preferred_direction(first, 3, 5);
    map.add_preferred_direction(first, 5, 3);
    map.add_preferred_direction(second, 3, 5);

    let mut marks = StandingMarks::default();
    direction_marks(&map, &mut marks);

    let ways: Vec<_> = marks
        .directions
        .iter()
        .map(|&(leg, two_way)| (leg.cell.gx, two_way))
        .collect();
    assert_eq!(ways, [(1, false), (0, true), (0, true)]);
}

#[test]
fn track_off_the_defaults_is_tinted_by_what_differs() {
    let mut map = line(0, 2);
    let ids: Vec<_> = (0..3).map(|x| map.track_id_at(x, 0).unwrap()).collect();
    for (&id, (speed, length)) in ids.iter().zip([(80.0, 100.0), (200.0, 50.0), (80.0, 50.0)]) {
        map.set_main_speed(id, speed);
        map.set_main_length(id, length);
    }

    let mut section = editor(map, Tool::Section);
    let tints = section.standing_marks().track_tints;
    assert_eq!(
        tints,
        [
            (cell(0, 0), TRACK_COLOR_SPEED),
            (cell(1, 0), TRACK_COLOR_LENGTH),
            (cell(2, 0), TRACK_COLOR_BOTH),
        ]
    );

    section.toggle_heatmap(crate::heatmap::HeatmapKind::Speed);
    assert!(section.standing_marks().track_tints.is_empty());

    section.set_tool(Tool::Select);
    assert!(section.standing_marks().track_tints.is_empty());
}
