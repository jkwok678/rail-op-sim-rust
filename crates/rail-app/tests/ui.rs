//! The window in a headless GPUI: gestures, keys and what gets painted.

#![cfg(test)]

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, PinchEvent, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, base, point, px, test::TestWindowExt as _,
};
use rail_app::{
    art::{ArtLibrary, Rgb},
    camera::{Camera, MAX_ZOOM, MIN_ZOOM, ZOOM_FACTOR, ZOOM_STEP, vec2},
    demo, headcode,
    map_view::{CACHE_BUDGET, MapView},
    shell::{self, Shell},
};

fn open(cx: &mut TestAppContext) -> (Entity<MapView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::init(cx).unwrap();
    });
    let art = Arc::new(ArtLibrary::load().unwrap());
    let scene = Arc::new(demo::scene(&art).unwrap());
    let built = Rc::new(RefCell::new(None));
    let out = built.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::new(scene, art, window, cx));
        *out.borrow_mut() = Some(shell.read(cx).map().clone());
        base::Root::new(shell, window, cx)
    });
    let map = built.borrow_mut().take().unwrap();
    frame(cx);
    (map, cx)
}

fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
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

    cx.simulate_mouse_down(start, MouseButton::Left, none);
    cx.simulate_mouse_move(start + point(px(30.), px(-20.)), MouseButton::Left, none);
    cx.simulate_mouse_move(point(px(-50.), px(-50.)), MouseButton::Left, none);
    cx.simulate_mouse_up(point(px(-50.), px(-50.)), MouseButton::Left, none);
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
