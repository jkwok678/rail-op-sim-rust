//! The window in a headless GPUI: gestures, keys and what gets painted.

#![cfg(test)]

use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, PinchEvent, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, base, point, px, test::TestWindowExt as _,
};
use rail_app::{
    art::{ArtLibrary, Rgb},
    camera::{CELL_SIZE, Camera, MAX_ZOOM, MIN_ZOOM, ZOOM_FACTOR, ZOOM_STEP, vec2},
    demo, headcode,
    map_view::{CACHE_BUDGET, MAX_LABEL_SIZE, MapView, Painted, label_size},
    railway::Source,
    scene::{MapScene, SceneLabel},
    shell::{self, Shell},
};
use rail_core::map::{HomeView, RailMap};

fn window(
    cx: &mut TestAppContext,
    scene: impl FnOnce(&ArtLibrary) -> MapScene,
) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::init(cx).unwrap();
    });
    let art = Arc::new(ArtLibrary::load().unwrap());
    let scene = Arc::new(scene(&art));
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::new(scene, art, window, cx));
        *out.borrow_mut() = Some(shell.clone());
        base::Root::new(shell, window, cx)
    });
    let shell = built.borrow_mut().take().unwrap();
    frame(cx);
    (shell, cx)
}

fn open(cx: &mut TestAppContext) -> (Entity<MapView>, &mut VisualTestContext) {
    let (shell, cx) = window(cx, |art| demo::scene(art).unwrap());
    let map = cx.read(|cx| shell.read(cx).map().clone());
    (map, cx)
}

/// A window that has opened a railway as the app does.
fn open_railway(
    cx: &mut TestAppContext,
    source: Source,
) -> (Entity<Shell>, Entity<MapView>, &mut VisualTestContext) {
    let (shell, cx) = window(cx, |_| MapScene::default());
    load(&shell, source, cx);
    let map = cx.read(|cx| shell.read(cx).map().clone());
    (shell, map, cx)
}

fn load(shell: &Entity<Shell>, source: Source, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open(source, window, cx));
    });
    frame(cx);
}

fn test_data(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-data")
        .join(file)
}

/// A file that is removed when the test ends.
struct TempFile(PathBuf);

impl TempFile {
    fn new(name: &str, text: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rail-app-{}-{name}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        Self(path)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn confirm_replace(cx: &mut VisualTestContext) {
    frame(cx);
    cx.update(|window, cx| window.click("replace-confirm", cx));
    frame(cx);
}

fn camera(map: &Entity<MapView>, cx: &mut VisualTestContext) -> Camera {
    frame(cx);
    cx.read(|cx| map.read(cx).camera())
}

#[gpui_kit::test]
fn opens_with_the_whole_railway_painted(cx: &mut TestAppContext) {
    let (map, cx) = open(cx);
    let (painted, camera) = cx.read(|cx| (map.read(cx).painted(), map.read(cx).camera()));
    assert!(painted.cells > 200, "{painted:?}");
    assert!(painted.headcodes >= 8, "{painted:?}");
    assert!(painted.cache_bytes > 0 && painted.cache_bytes <= CACHE_BUDGET);
    assert!(camera.zoom() > MIN_ZOOM && camera.zoom() <= MAX_ZOOM);
}

#[gpui_kit::test]
fn keys_zoom_and_fit_and_so_does_the_button(cx: &mut TestAppContext) {
    let (map, cx) = open(cx);
    let fitted = camera(&map, cx);

    cx.simulate_keystrokes("=");
    let closer = camera(&map, cx);
    assert!((closer.zoom() - fitted.zoom() - ZOOM_STEP).abs() < 1e-9);
    cx.simulate_keystrokes("- -");
    assert!(camera(&map, cx).zoom() < fitted.zoom());

    cx.simulate_keystrokes("f");
    assert_eq!(camera(&map, cx), fitted);

    cx.simulate_keystrokes("=");
    cx.update(|window, cx| window.click("fit", cx));
    assert_eq!(camera(&map, cx), fitted);

    // why: the button must not take the keys away.
    cx.simulate_keystrokes("=");
    assert_ne!(camera(&map, cx), fitted);
}

#[gpui_kit::test]
fn dragging_pans_even_past_the_edge_of_the_map(cx: &mut TestAppContext) {
    let (map, cx) = open(cx);
    let before = camera(&map, cx);
    let start = cx.read(|cx| map.read(cx).bounds().center());
    let none = Modifiers::default();

    cx.simulate_mouse_down(start, MouseButton::Middle, none);
    cx.simulate_mouse_move(start + point(px(30.), px(-20.)), MouseButton::Middle, none);
    cx.simulate_mouse_move(point(px(-50.), px(-50.)), MouseButton::Middle, none);
    cx.simulate_mouse_up(point(px(-50.), px(-50.)), MouseButton::Middle, none);
    let after = camera(&map, cx);
    let moved = point(px(-50.), px(-50.)) - start;
    assert_eq!(after.zoom(), before.zoom());
    assert!((after.pan().x - before.pan().x - f64::from(f32::from(moved.x))).abs() < 0.01);
    assert!((after.pan().y - before.pan().y - f64::from(f32::from(moved.y))).abs() < 0.01);

    cx.simulate_mouse_move(start, None, none);
    assert_eq!(camera(&map, cx), after);
}

#[gpui_kit::test]
fn scroll_and_pinch_zoom_about_the_pointer(cx: &mut TestAppContext) {
    let (map, cx) = open(cx);
    let before = camera(&map, cx);
    let bounds = cx.read(|cx| map.read(cx).bounds());
    let position = bounds.origin + point(px(200.), px(100.));
    let anchor = vec2(200.0, 100.0);
    let world = before.screen_to_world(anchor);

    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    });
    let scrolled = camera(&map, cx);
    assert!((scrolled.zoom() - before.zoom() * ZOOM_FACTOR).abs() < 1e-9);
    let held = scrolled.world_to_screen(world);
    assert!((held.x - anchor.x).abs() < 1e-6 && (held.y - anchor.y).abs() < 1e-6);

    cx.simulate_event(PinchEvent {
        position,
        delta: -0.2,
        ..Default::default()
    });
    let pinched = camera(&map, cx);
    assert!((pinched.zoom() - scrolled.zoom() * 0.8).abs() < 1e-6);
}

#[gpui_kit::test]
fn a_still_map_is_not_painted_again(cx: &mut TestAppContext) {
    let (map, cx) = open(cx);
    // why: at the limit, another step changes nothing.
    for _ in 0..20 {
        cx.simulate_keystrokes("=");
    }
    frame(cx);
    let frames = cx.read(|cx| map.read(cx).painted().frames);
    let painted_after = Rc::new(RefCell::new(0));
    let _observe = cx.update(|_, cx| {
        let count = painted_after.clone();
        cx.observe(&map, move |_, _| *count.borrow_mut() += 1)
    });
    cx.simulate_keystrokes("=");
    let far = point(px(10.), px(200.));
    cx.simulate_mouse_move(far, None, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(*painted_after.borrow(), 0);
    assert!(frames > 0);
}

#[gpui_kit::test]
fn zooming_through_many_sizes_keeps_the_cache_bounded(cx: &mut TestAppContext) {
    let (map, cx) = open(cx);
    for step in 0..60 {
        let zoom = MIN_ZOOM + f64::from(step) * 0.02;
        cx.update(|_, cx| {
            map.update(cx, |map, cx| {
                map.set_camera(Camera::new(zoom, vec2(400.0, 500.0)), cx);
            });
        });
        frame(cx);
        let bytes = cx.read(|cx| map.read(cx).painted().cache_bytes);
        assert!(bytes <= CACHE_BUDGET, "{bytes}");
    }
}

#[gpui_kit::test]
fn a_turned_headcode_is_rasterised_with_ink_on_its_plate(cx: &mut TestAppContext) {
    let renderer = cx.update(|cx| cx.svg_renderer());
    for direction in 0..8 {
        let plate = headcode::plate("1A23", f64::from(direction) * 45.0, Rgb(200, 210, 220), 3.0);
        let image = headcode::rasterise(&renderer, &plate).unwrap();
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (plate.width, plate.height));
        let pixels = image.as_bytes(0).unwrap();
        let count = |bgra: [u8; 4]| {
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| **p == bgra)
                .count()
        };
        assert!(count([220, 210, 200, 255]) > 200, "plate {direction}");
        assert!(count([42, 23, 15, 255]) > 30, "text {direction}");
    }
}

#[gpui_kit::test]
fn a_real_railway_opens_fitted_and_pans_and_zooms(cx: &mut TestAppContext) {
    let (shell, map, cx) = open_railway(cx, Source::Bundled);
    assert_eq!(
        cx.window_title().as_deref(),
        Some("Lea Valley.railway.yaml \u{2014} rail-op-sim")
    );
    assert!(cx.read(|cx| shell.read(cx).problem(cx).is_none()));
    let fitted = camera(&map, cx);
    let (painted, scene_cells) = cx.read(|cx| {
        let map = map.read(cx);
        (map.painted(), map.scene().cells.len())
    });
    assert!(fitted.zoom() > MIN_ZOOM, "{}", fitted.zoom());
    assert_eq!(painted.cells, scene_cells, "the whole railway is in view");

    let start = cx.read(|cx| map.read(cx).bounds().center());
    let none = Modifiers::default();
    // why: while a railway is edited the left button is the tool's, and the middle one pans.
    cx.simulate_mouse_down(start, MouseButton::Middle, none);
    cx.simulate_mouse_move(start + point(px(60.), px(20.)), MouseButton::Middle, none);
    cx.simulate_mouse_up(start + point(px(60.), px(20.)), MouseButton::Middle, none);
    assert!((camera(&map, cx).pan().x - fitted.pan().x - 60.0).abs() < 0.01);

    for _ in 0..30 {
        cx.simulate_keystrokes("=");
    }
    assert_eq!(camera(&map, cx).zoom(), MAX_ZOOM);
    let close = cx.read(|cx| map.read(cx).painted());
    assert!(close.cells > 0 && close.cells < painted.cells, "{close:?}");
    assert!(close.cache_bytes <= CACHE_BUDGET);

    cx.simulate_keystrokes("f");
    assert_eq!(camera(&map, cx), fitted);
}

#[gpui_kit::test]
fn a_still_window_draws_no_frames(cx: &mut TestAppContext) {
    let (_, map, cx) = open_railway(cx, Source::Bundled);
    let before = cx.read(|cx| map.read(cx).painted().frames);
    for _ in 0..100 {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert_eq!(cx.read(|cx| map.read(cx).painted().frames), before);
}

#[gpui_kit::test]
fn a_bad_file_is_explained_and_the_railway_stays(cx: &mut TestAppContext) {
    let (shell, map, cx) = open_railway(cx, Source::Bundled);
    let title = cx.window_title();
    let cells = cx.read(|cx| map.read(cx).scene().cells.len());
    let bad = TempFile::new("bad.yaml", "version: 99\n");

    load(&shell, Source::File(bad.0.clone()), cx);
    let problem = cx.read(|cx| shell.read(cx).problem(cx).map(str::to_owned));
    let name = bad.0.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        problem,
        Some(format!("{name}: Unsupported map version: 99 (expected 1)."))
    );
    assert_eq!(cx.window_title(), title);
    assert_eq!(cx.read(|cx| map.read(cx).scene().cells.len()), cells);

    load(
        &shell,
        Source::File(test_data("GB-Midland-Main-Line-South/railway.yaml")),
        cx,
    );
    confirm_replace(cx);
    assert!(cx.read(|cx| shell.read(cx).problem(cx).is_none()));
    assert_eq!(
        cx.window_title().as_deref(),
        Some("railway.yaml \u{2014} rail-op-sim")
    );
    assert!(cx.read(|cx| map.read(cx).scene().cells.len()) > cells);
}

#[gpui_kit::test]
fn the_open_key_and_button_ask_for_a_file_and_load_it(cx: &mut TestAppContext) {
    let (shell, map, cx) = open_railway(cx, Source::Bundled);
    let cells = cx.read(|cx| map.read(cx).scene().cells.len());

    cx.simulate_keystrokes("secondary-o");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && options.multiple);
        None
    });
    frame(cx);
    assert!(cx.read(|cx| shell.read(cx).problem(cx).is_none()));
    assert_eq!(cx.read(|cx| map.read(cx).scene().cells.len()), cells);

    cx.update(|window, cx| window.click("open", cx));
    cx.run_until_parked();
    cx.simulate_path_prompt_response(|_| {
        Some(vec![test_data("GB-Midland-Main-Line-South/railway.yaml")])
    });
    frame(cx);
    confirm_replace(cx);
    assert!(cx.read(|cx| map.read(cx).scene().cells.len()) > cells);
}

#[gpui_kit::test]
fn a_railway_opens_on_its_home_view_and_f_shows_the_whole(cx: &mut TestAppContext) {
    let text = std::fs::read_to_string(test_data("Lea Valley.railway.yaml")).unwrap();
    let mut railway = RailMap::from_yaml(&text).unwrap();
    railway.set_home(Some(HomeView {
        left: 40.0,
        bottom: -25.0,
        right: 60.0,
        top: -12.0,
    }));
    let file = TempFile::new("home.yaml", &railway.to_yaml().unwrap());
    let (_, map, cx) = open_railway(cx, Source::File(file.0.clone()));

    let home = camera(&map, cx);
    let bounds = cx.read(|cx| map.read(cx).bounds());
    let middle = home.screen_to_world(vec2(
        f64::from(f32::from(bounds.size.width)) / 2.0,
        f64::from(f32::from(bounds.size.height)) / 2.0,
    ));
    assert!((middle.x - 50.0 * CELL_SIZE).abs() < 1e-6, "{middle:?}");
    assert!((middle.y - 18.5 * CELL_SIZE).abs() < 1e-6, "{middle:?}");

    cx.simulate_keystrokes("f");
    assert!(camera(&map, cx).zoom() < home.zoom());
}

fn labelled(cx: &mut TestAppContext, labels: Vec<SceneLabel>) -> Painted {
    let (shell, cx) = window(cx, |_| MapScene {
        labels,
        ..Default::default()
    });
    let map = cx.read(|cx| shell.read(cx).map().clone());
    cx.read(|cx| map.read(cx).painted())
}

fn label(text: &str, point_size: f32) -> SceneLabel {
    SceneLabel {
        text: text.to_owned(),
        point_size,
        underline: true,
        strikethrough: true,
        ..Default::default()
    }
}

#[gpui_kit::test]
fn a_label_with_line_breaks_paints_each_line(cx: &mut TestAppContext) {
    for (text, lines) in [
        ("Old Street", 1),
        ("Old\nStreet", 2),
        ("Old\r\nStreet\rStation", 3),
        // why: an empty line keeps its place but has nothing to paint.
        ("Old\n\nStreet\n", 2),
        ("", 0),
    ] {
        let painted = labelled(cx, vec![label(text, 12.0)]);
        assert_eq!(painted.label_lines, lines, "{text:?}");
    }
}

#[gpui_kit::test]
fn a_label_of_any_size_is_painted_or_left_out(cx: &mut TestAppContext) {
    for size in [0.01, 12.0, 1e9, f32::MAX] {
        let painted = labelled(cx, vec![label("Old\nStreet", size)]);
        assert_eq!(painted.label_lines, 2, "{size}");
    }
    for size in [0.0, -0.0, -12.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let painted = labelled(cx, vec![label("Old\nStreet", size)]);
        assert_eq!(painted.label_lines, 0, "{size}");
    }
    // why: glyphs are only drawn to bitmaps with a real screen, so the limit itself is checked here.
    let limit = Some(MAX_LABEL_SIZE as f32);
    assert_eq!(label_size(12.0, 1.5), Some(36.0));
    assert_eq!(label_size(1e9, MAX_ZOOM), limit);
    assert_eq!(label_size(f32::MAX, MAX_ZOOM), limit);
}
