use super::*;

fn close(a: Vec2, b: Vec2) {
    assert!(
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9,
        "{a:?} != {b:?}"
    );
}

#[test]
fn screen_and_world_are_inverses() {
    let camera = Camera::new(0.7, vec2(123.0, -45.0));
    let screen = vec2(300.5, 17.25);
    close(
        camera.world_to_screen(camera.screen_to_world(screen)),
        screen,
    );
}

#[test]
fn grid_up_is_screen_up() {
    let camera = Camera::default();
    close(camera.grid_to_screen(2.0, 3.0), vec2(64.0, -96.0));
}

#[test]
fn a_cell_is_centred_on_its_grid_point() {
    let camera = Camera::default();
    assert_eq!(camera.cell_at(vec2(15.9, -15.9)), (0, 0));
    assert_eq!(camera.cell_at(vec2(16.1, 0.0)), (1, 0));
    assert_eq!(camera.cell_at(vec2(-16.1, -16.1)), (-1, 1));
}

#[test]
fn zooming_keeps_the_anchor_still() {
    let mut camera = Camera::new(0.5, vec2(10.0, 20.0));
    let anchor = vec2(400.0, 250.0);
    let world = camera.screen_to_world(anchor);
    for factor in [ZOOM_FACTOR, 1.9, 0.3, 100.0, 1e-6] {
        camera.zoom_by(factor, anchor);
        close(camera.world_to_screen(world), anchor);
    }
}

#[test]
fn zoom_stays_within_the_limits() {
    let mut camera = Camera::default();
    camera.zoom_by(100.0, Vec2::default());
    assert_eq!(camera.zoom(), MAX_ZOOM);
    camera.zoom_by(1e-6, Vec2::default());
    assert_eq!(camera.zoom(), MIN_ZOOM);
    assert_eq!(Camera::new(9.0, Vec2::default()).zoom(), MAX_ZOOM);
}

#[test]
fn fit_centres_the_railway_inside_the_padding() {
    let cells = CellRange {
        min_x: 10,
        max_x: 49,
        min_y: -4,
        max_y: 5,
    };
    let mut camera = Camera::default();
    let viewport = vec2(1000.0, 600.0);
    camera.fit(Some(cells), viewport);
    assert_eq!(camera.zoom(), (1000.0 - 80.0) / (40.0 * CELL_SIZE));
    close(camera.grid_to_screen(29.5, 0.5), vec2(500.0, 300.0));
    close(
        vec2(camera.grid_to_screen(9.5, 0.0).x, 0.0),
        vec2(FIT_PADDING, 0.0),
    );
}

#[test]
fn fit_is_clamped_and_an_empty_map_has_the_opening_view() {
    let one = CellRange::containing([(3, 4)]);
    let mut camera = Camera::default();
    camera.fit(one, vec2(1000.0, 600.0));
    assert_eq!(camera.zoom(), MAX_ZOOM);
    close(camera.grid_to_screen(3.0, 4.0), vec2(500.0, 300.0));

    let huge = CellRange::containing([(0, 0), (9000, 9000)]);
    camera.fit(huge, vec2(1000.0, 600.0));
    assert_eq!(camera.zoom(), MIN_ZOOM);
    close(camera.grid_to_screen(4500.0, 4500.0), vec2(500.0, 300.0));

    camera.fit(None, vec2(720.0, 720.0));
    assert_eq!(camera.zoom(), 1.0);
    close(camera.grid_to_screen(0.0, 0.0), vec2(360.0, 360.0));
}

#[test]
fn a_viewport_smaller_than_the_padding_does_not_break_the_zoom() {
    let mut camera = Camera::default();
    camera.fit(CellRange::containing([(0, 0)]), vec2(10.0, 10.0));
    assert_eq!(camera.zoom(), MIN_ZOOM);
}

#[test]
fn containing_takes_in_every_cell() {
    let range = CellRange::containing([(2, -1), (-3, 7), (0, 0)]).unwrap();
    assert_eq!((range.min_x, range.max_x), (-3, 2));
    assert_eq!((range.min_y, range.max_y), (-1, 7));
    assert!(range.contains(-3, 7));
    assert!(!range.contains(-4, 0));
    assert_eq!(CellRange::containing([]), None);
}

#[test]
fn the_visible_range_is_exactly_the_cells_that_touch_the_viewport() {
    let viewport = vec2(321.0, 207.0);
    for (zoom, pan) in [
        (0.25, vec2(3.0, 9.0)),
        (0.83, vec2(-411.5, 77.3)),
        (1.5, vec2(0.0, 0.0)),
    ] {
        let camera = Camera::new(zoom, pan);
        let range = camera.visible_cells(viewport);
        let half = CELL_SIZE * zoom / 2.0;
        for x in range.min_x - 2..=range.max_x + 2 {
            for y in range.min_y - 2..=range.max_y + 2 {
                let centre = camera.grid_to_screen(f64::from(x), f64::from(y));
                let touches = centre.x + half > 0.0
                    && centre.x - half < viewport.x
                    && centre.y + half > 0.0
                    && centre.y - half < viewport.y;
                if touches {
                    assert!(range.contains(x, y), "{zoom} {x} {y}");
                }
            }
        }
    }
}

#[test]
fn neighbouring_cells_meet_at_every_zoom() {
    for step in 0..=1250 {
        let zoom = MIN_ZOOM + f64::from(step) * 0.001;
        for scale in [1.0, 1.25, 2.0] {
            let camera = Camera::new(zoom, vec2(13.37, -7.77));
            let origin = vec2(0.5, 33.3);
            for i in -20..20 {
                let here = camera.cell_rect(i, i, origin, scale);
                let right = camera.cell_rect(i + 1, i, origin, scale);
                let above = camera.cell_rect(i, i + 1, origin, scale);
                assert_eq!(here.x + here.width, right.x, "{zoom} {scale} {i}");
                assert_eq!(above.y + above.height, here.y, "{zoom} {scale} {i}");
                let exact = CELL_SIZE * zoom * scale;
                assert!((f64::from(here.width) - exact).abs() <= 1.0);
                assert!((f64::from(here.height) - exact).abs() <= 1.0);
            }
        }
    }
}

#[test]
fn scrolling_away_zooms_in_by_one_step_a_notch() {
    assert_eq!(Scroll::Lines(3.0).zoom_factor(), ZOOM_FACTOR);
    assert_eq!(Scroll::Lines(-0.5).zoom_factor(), 1.0 / ZOOM_FACTOR);
    assert_eq!(Scroll::Lines(0.0).zoom_factor(), 1.0);
    assert_eq!(Scroll::Pixels(40.0).zoom_factor(), ZOOM_FACTOR);
    let halves = Scroll::Pixels(-20.0).zoom_factor().powi(2);
    assert!((halves - 1.0 / ZOOM_FACTOR).abs() < 1e-12);
}
