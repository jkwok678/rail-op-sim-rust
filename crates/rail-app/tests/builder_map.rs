//! The map while a railway is built, in a headless GPUI: what the mouse and Space do, and when it draws.

#![cfg(test)]

use std::{cell::RefCell, io::Cursor, rc::Rc, sync::Arc};

use gpui_kit::{
    AppContext as _, Context, CursorStyle, Entity, FocusHandle, IntoElement, KeyDownEvent,
    KeyUpEvent, Keystroke, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, base, div, point, prelude::*, px,
    test::TestWindowExt as _,
};
use rail_app::{
    art::ArtLibrary,
    camera::{CELL_SIZE, Camera, vec2},
    map_view::{MapEvent, MapView, Painted},
    scene::MapScene,
};
use rail_core::{
    elements::Font,
    map::{RailMap, pictures::create_picture_image},
    timetable::Cell,
    track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind, Turn},
};
use rail_editor::{
    Editor,
    heatmap::HeatmapKind,
    pieces::Piece,
    tools::{Tool, text::LabelKind},
};

fn straight() -> Subtype {
    Subtype::of_kind(TrackKind::Straight)
        .into_iter()
        .find(|s| s.as_str() == "STRAIGHTH")
        .unwrap()
}

/// A line along y = 0 from x = -3 to 3.
fn line() -> RailMap {
    let mut map = RailMap::new();
    map.set_image_size(1.0);
    for x in -3..=3 {
        let data = TrackData::with_options(straight(), TrackDataOptions::default());
        map.add_track(data, x, 0).unwrap();
    }
    map
}

/// The map beside something that types, as a field does.
struct Host {
    map: Entity<MapView>,
    field: FocusHandle,
    typed: Rc<RefCell<usize>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let typed = self.typed.clone();
        div().size_full().child(self.map.clone()).child(
            div()
                .absolute()
                .size(px(1.))
                .key_context("Input")
                .track_focus(&self.field)
                .on_key_down(move |_, _, _| *typed.borrow_mut() += 1),
        )
    }
}

struct Window_ {
    map: Entity<MapView>,
    editor: Entity<Editor>,
    clicks: Rc<RefCell<usize>>,
    field: FocusHandle,
    typed: Rc<RefCell<usize>>,
}

fn open(railway: RailMap, cx: &mut TestAppContext) -> (Window_, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let art = Arc::new(ArtLibrary::load().unwrap());
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let clicks = Rc::new(RefCell::new(0));
    let heard = clicks.clone();
    let typed = Rc::new(RefCell::new(0));
    let keys = typed.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let editor = cx.new(|_| Editor::new(Arc::new(railway)));
        let map = cx.new(|_| MapView::new(Arc::new(MapScene::default()), art));
        map.update(cx, |map, cx| map.edit(editor.clone(), cx));
        cx.subscribe(&map, move |_, _, event: &MapEvent, _| {
            if matches!(event, MapEvent::Clicked(..)) {
                *heard.borrow_mut() += 1;
            }
        })
        .detach();
        let field = cx.focus_handle();
        *out.borrow_mut() = Some((map.clone(), editor, field.clone()));
        let host = cx.new(|_| Host {
            map,
            field,
            typed: keys,
        });
        base::Root::new(host, window, cx)
    });
    let (map, editor, field) = built.borrow_mut().take().unwrap();
    let window = Window_ {
        map,
        editor,
        clicks,
        field,
        typed,
    };
    cx.update(|window, cx| window.render_frame(cx));
    look_at(&window, 1.0, (0.0, 0.0), cx);
    (window, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn look_at(w: &Window_, zoom: f64, at: (f64, f64), cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        w.map.update(cx, |map, cx| {
            let size = map.bounds().size;
            let pan = vec2(
                f64::from(f32::from(size.width)) / 2.0 - at.0 * CELL_SIZE * zoom,
                f64::from(f32::from(size.height)) / 2.0 + at.1 * CELL_SIZE * zoom,
            );
            map.set_camera(Camera::new(zoom, pan), cx);
        });
    });
    settle(cx);
}

/// Where a point of the grid is in the window.
fn spot(w: &Window_, x: f64, y: f64, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.read(|cx| {
        let map = w.map.read(cx);
        let at = map.camera().grid_to_screen(x, y);
        map.bounds().origin + point(px(at.x as f32), px(at.y as f32))
    })
}

fn edit(w: &Window_, cx: &mut VisualTestContext, act: impl FnOnce(&mut Editor)) {
    cx.update(|_, cx| {
        w.editor.update(cx, |editor, cx| {
            act(editor);
            cx.notify();
        });
    });
    settle(cx);
}

fn read<R>(w: &Window_, cx: &mut VisualTestContext, ask: impl FnOnce(&Editor) -> R) -> R {
    cx.read(|cx| ask(w.editor.read(cx)))
}

fn camera(w: &Window_, cx: &mut VisualTestContext) -> Camera {
    cx.read(|cx| w.map.read(cx).camera())
}

fn painted(w: &Window_, cx: &mut VisualTestContext) -> Painted {
    cx.read(|cx| w.map.read(cx).painted())
}

fn cursor(w: &Window_, cx: &mut VisualTestContext) -> Option<CursorStyle> {
    cx.read(|cx| w.map.read(cx).cursor(cx))
}

fn art_at(w: &Window_, x: i32, y: i32, cx: &mut VisualTestContext) -> Vec<&'static str> {
    cx.read(|cx| w.map.read(cx).art_at(x, y))
}

fn hover(w: &Window_, x: f64, y: f64, cx: &mut VisualTestContext) {
    let at = spot(w, x, y, cx);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    settle(cx);
}

fn click(w: &Window_, x: f64, y: f64, button: MouseButton, cx: &mut VisualTestContext) {
    let at = spot(w, x, y, cx);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, button, Modifiers::none());
    cx.simulate_mouse_up(at, button, Modifiers::none());
    settle(cx);
}

fn drag(
    w: &Window_,
    from: (f64, f64),
    to: (f64, f64),
    button: MouseButton,
    cx: &mut VisualTestContext,
) {
    let from = spot(w, from.0, from.1, cx);
    let to = spot(w, to.0, to.1, cx);
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, button, Modifiers::none());
    cx.simulate_mouse_move(to, button, Modifiers::none());
    cx.simulate_mouse_up(to, button, Modifiers::none());
    settle(cx);
}

fn space(down: bool, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("space").unwrap();
    if down {
        cx.simulate_event(KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        });
    } else {
        cx.simulate_event(KeyUpEvent { keystroke });
    }
    settle(cx);
}

fn choose_straight(w: &Window_, cx: &mut VisualTestContext) {
    edit(w, cx, |editor| {
        editor.set_tool(Tool::Add);
        editor.choose_piece(Piece::Track(straight(), SignalAspect::FourAspect));
    });
}

#[gpui_kit::test]
fn a_click_places_a_piece_and_a_right_click_takes_it_away(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    choose_straight(&w, cx);
    let before = camera(&w, cx);
    click(&w, 0.0, 2.0, MouseButton::Left, cx);
    assert!(read(&w, cx, |e| e.map().track_at(0, 2).is_some()));
    assert_eq!(art_at(&w, 0, 2, cx), ["straightH.svg"]);
    assert_eq!(camera(&w, cx), before);
    click(&w, 0.0, 2.0, MouseButton::Right, cx);
    assert!(read(&w, cx, |e| e.map().track_at(0, 2).is_none()));
    assert!(art_at(&w, 0, 2, cx).is_empty());
    assert_eq!(*w.clicks.borrow(), 0);
}

#[gpui_kit::test]
fn the_piece_in_hand_follows_the_pointer_and_a_camera_that_moves(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    choose_straight(&w, cx);
    let ghost = |cx: &mut VisualTestContext| read(&w, cx, |e| e.gesture_marks().ghost.map(|g| g.1));
    hover(&w, 1.0, 3.0, cx);
    assert_eq!(ghost(cx), Some(Cell { gx: 1, gy: 3 }));
    look_at(&w, 1.0, (2.0, 0.0), cx);
    assert_eq!(ghost(cx), Some(Cell { gx: 3, gy: 3 }));
    let outside = point(px(-20.), px(-20.));
    cx.simulate_mouse_move(outside, None, Modifiers::none());
    settle(cx);
    assert_eq!(ghost(cx), None);
}

#[gpui_kit::test]
fn a_drag_selects_an_area_and_does_not_move_the_map(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    let before = camera(&w, cx);
    drag(&w, (-2.0, 1.0), (2.0, -1.0), MouseButton::Left, cx);
    let area = read(&w, cx, |e| e.selected_area).unwrap();
    assert_eq!(
        (area.left, area.bottom, area.right, area.top),
        (-2, -1, 2, 1)
    );
    assert_eq!(camera(&w, cx), before);
}

#[gpui_kit::test]
fn a_release_off_the_map_ends_the_drag_as_abandoned(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    choose_straight(&w, cx);
    let at = spot(&w, 0.0, 2.0, cx);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(
        point(px(-5.), px(-5.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    settle(cx);
    assert!(read(&w, cx, |e| e.map().track_at(0, 2).is_none()));
}

#[gpui_kit::test]
fn the_middle_button_and_space_move_the_map(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    let before = camera(&w, cx);
    drag(&w, (0.0, 1.0), (2.0, 1.0), MouseButton::Middle, cx);
    let after = camera(&w, cx);
    assert_eq!(after.pan().x - before.pan().x, 2.0 * CELL_SIZE);
    assert_eq!(read(&w, cx, |e| e.selected_area), None);

    hover(&w, 0.0, 1.0, cx);
    space(true, cx);
    assert_eq!(cursor(&w, cx), Some(CursorStyle::OpenHand));
    // why: a held key repeats.
    space(true, cx);
    drag(&w, (0.0, 1.0), (1.0, 1.0), MouseButton::Left, cx);
    assert_eq!(camera(&w, cx).pan().x - after.pan().x, CELL_SIZE);
    assert_eq!(read(&w, cx, |e| e.selected_area), None);
    space(false, cx);
    assert_eq!(cursor(&w, cx), Some(CursorStyle::Arrow));
    drag(&w, (-1.0, 1.0), (1.0, -1.0), MouseButton::Left, cx);
    assert!(read(&w, cx, |e| e.selected_area).is_some());
}

#[gpui_kit::test]
fn space_still_types_in_a_field(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    hover(&w, 0.0, 1.0, cx);
    cx.update(|window, cx| window.focus(&w.field, cx));
    settle(cx);
    space(true, cx);
    assert_eq!(*w.typed.borrow(), 1);
    assert_eq!(cursor(&w, cx), Some(CursorStyle::Arrow));
}

#[gpui_kit::test]
fn a_map_that_cannot_be_edited_drags_and_reports_clicks(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    edit(&w, cx, |editor| editor.set_editable(false));
    assert_eq!(cursor(&w, cx), None);
    let before = camera(&w, cx);
    drag(&w, (0.0, 1.0), (1.0, 1.0), MouseButton::Left, cx);
    assert_eq!(camera(&w, cx).pan().x - before.pan().x, CELL_SIZE);
    click(&w, 0.0, 0.0, MouseButton::Left, cx);
    assert_eq!(*w.clicks.borrow(), 1);
    assert_eq!(read(&w, cx, |e| e.selected_element), None);
}

#[gpui_kit::test]
fn a_still_pointer_and_a_moving_one_that_changes_nothing_draw_nothing(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    edit(&w, cx, |editor| editor.show_link_highlights = true);
    hover(&w, 0.0, 0.0, cx);
    let frames = painted(&w, cx).frames;
    let asked = cx.read(|cx| w.map.read(cx).marks_asked());
    let at = spot(&w, 0.0, 0.0, cx);
    for x in 1..6 {
        cx.simulate_mouse_move(
            at + point(px(x as f32 * 20.), px(40.)),
            None,
            Modifiers::none(),
        );
        cx.run_until_parked();
    }
    assert_eq!(painted(&w, cx).frames, frames);
    assert_eq!(cx.read(|cx| w.map.read(cx).marks_asked()), asked);
}

#[gpui_kit::test]
fn an_edit_lays_the_scene_out_again_without_moving_the_camera(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    look_at(&w, 0.8, (1.0, 1.0), cx);
    let before = camera(&w, cx);
    let asked = cx.read(|cx| w.map.read(cx).marks_asked());
    choose_straight(&w, cx);
    click(&w, 0.0, 3.0, MouseButton::Left, cx);
    edit(&w, cx, Editor::undo);
    assert!(art_at(&w, 0, 3, cx).is_empty());
    edit(&w, cx, Editor::redo);
    assert_eq!(art_at(&w, 0, 3, cx).len(), 1);
    assert_eq!(camera(&w, cx), before);
    assert!(cx.read(|cx| w.map.read(cx).marks_asked()) > asked);
}

#[gpui_kit::test]
fn the_cursor_follows_the_tool_and_what_is_under_it(cx: &mut TestAppContext) {
    let mut railway = line();
    let font: Font =
        serde_json::from_value(serde_json::json!({"family": "Arial", "pointSize": 12.0})).unwrap();
    railway.create_add_text(0.0, 3.0, "Junction", font);
    let (w, cx) = open(railway, cx);
    assert_eq!(cursor(&w, cx), Some(CursorStyle::Arrow));
    edit(&w, cx, |editor| editor.set_tool(Tool::Add));
    assert_eq!(cursor(&w, cx), Some(CursorStyle::Arrow));
    choose_straight(&w, cx);
    assert_eq!(cursor(&w, cx), Some(CursorStyle::Crosshair));
    edit(&w, cx, |editor| editor.set_tool(Tool::Text));
    assert_eq!(cursor(&w, cx), Some(CursorStyle::IBeam));
    // why: the label is wider than a cell, so this is inside it only if it was measured.
    hover(&w, 1.2, 3.0, cx);
    assert_eq!(cursor(&w, cx), Some(CursorStyle::OpenHand));
    drag(&w, (1.2, 3.0), (1.2, 5.0), MouseButton::Left, cx);
    let at = read(&w, cx, |e| {
        e.map()
            .texts()
            .next()
            .map(|(_, t)| (t.location_x(), t.location_y()))
    });
    assert_eq!(at, Some((0.0, 5.0)));
    hover(&w, 1.2, 3.0, cx);
    assert_eq!(cursor(&w, cx), Some(CursorStyle::IBeam));
}

#[gpui_kit::test]
fn a_cut_piece_follows_the_pointer(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    drag(&w, (-1.0, 0.0), (1.0, 0.0), MouseButton::Left, cx);
    edit(&w, cx, |editor| {
        editor.cut_selection();
    });
    let held = |cx: &mut VisualTestContext| read(&w, cx, |e| e.held.as_ref().map(|h| h.at));
    hover(&w, 0.0, 3.0, cx);
    let first = held(cx).unwrap();
    let frames = painted(&w, cx).frames;
    hover(&w, 2.0, 4.0, cx);
    let second = held(cx).unwrap();
    assert_eq!((second.gx - first.gx, second.gy - first.gy), (2, 1));
    assert!(painted(&w, cx).frames > frames);
    edit(&w, cx, |editor| editor.turn_selection(Turn::Right));
    click(&w, 2.0, 4.0, MouseButton::Left, cx);
    assert!(read(&w, cx, |e| e.held.is_none()));
    assert!(art_at(&w, 2, 4, cx).contains(&"straightV.svg"));
}

#[gpui_kit::test]
fn a_picture_is_drawn_and_goes_with_its_removal(cx: &mut TestAppContext) {
    let mut png = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 40, 40, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let picture = Arc::new(create_picture_image("red.png", png.get_ref()).unwrap());
    let mut railway = line();
    railway.add_picture(picture, -2.0, 4.0).unwrap();
    let (w, cx) = open(railway, cx);
    assert_eq!(painted(&w, cx).pictures, 1);
    edit(&w, cx, |editor| {
        editor.set_tool(Tool::Text);
        editor.set_label_kind(LabelKind::Picture);
    });
    click(&w, 0.0, 3.0, MouseButton::Right, cx);
    assert_eq!(painted(&w, cx).pictures, 0);
    edit(&w, cx, Editor::undo);
    assert_eq!(painted(&w, cx).pictures, 1);
}

#[gpui_kit::test]
fn a_heatmap_is_asked_for_when_it_or_its_ends_change(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    let asked = |cx: &mut VisualTestContext| cx.read(|cx| w.map.read(cx).marks_asked());
    edit(&w, cx, |editor| editor.set_tool(Tool::Section));
    let before = asked(cx);
    edit(&w, cx, |editor| editor.toggle_heatmap(HeatmapKind::Speed));
    assert_eq!(asked(cx), before + 1);
    cx.update(|_, cx| {
        w.map
            .update(cx, |map, cx| map.set_heatmap_red_high(true, cx))
    });
    settle(cx);
    assert_eq!(asked(cx), before + 2);
    hover(&w, 0.0, 0.0, cx);
    assert_eq!(asked(cx), before + 2);
}

#[gpui_kit::test]
fn the_grid_is_drawn_again_only_when_switched(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    let frames = painted(&w, cx).frames;
    let set = |on, cx: &mut VisualTestContext| {
        cx.update(|_, cx| w.map.update(cx, |map, cx| map.set_grid(on, cx)));
        cx.run_until_parked();
    };
    set(false, cx);
    assert_eq!(painted(&w, cx).frames, frames);
    set(true, cx);
    cx.update(|window, cx| window.render_frame(cx));
    assert!(painted(&w, cx).frames > frames);
}

#[gpui_kit::test]
fn the_home_view_is_what_shows_less_its_margin(cx: &mut TestAppContext) {
    let (w, cx) = open(line(), cx);
    let size = cx.read(|cx| w.map.read(cx).bounds().size);
    let home = cx.read(|cx| w.map.read(cx).visible_home()).unwrap();
    let half = (f64::from(f32::from(size.width)) / 2.0 - 40.0) / CELL_SIZE;
    assert!((home.right - half).abs() < 1e-6, "{home:?}");
    assert!((home.left + half).abs() < 1e-6, "{home:?}");
    assert!(home.top > home.bottom);
    let before = camera(&w, cx);
    edit(&w, cx, |editor| editor.set_home(home));
    look_at(&w, 0.5, (9.0, 9.0), cx);
    cx.update(|_, cx| w.map.update(cx, MapView::go_home));
    settle(cx);
    let after = camera(&w, cx);
    assert!((after.zoom() - before.zoom()).abs() < 1e-6);
    assert!((after.pan().x - before.pan().x).abs() < 1e-6);
}
