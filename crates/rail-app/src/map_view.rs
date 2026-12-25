//! The map: one canvas that paints a scene, and the gestures that move it.

mod operate;
mod overlay;
mod pointer;

use std::sync::Arc;

use gpui_kit::{component::ActiveTheme as _, prelude::*, *};
use image::{Frame, RgbaImage};
use rail_core::timetable::Cell;
use smallvec::smallvec;

use crate::{
    art::{ArtId, ArtLibrary, Palette, Rgb, signal_track_lie},
    cache::Cache,
    camera::{CELL_SIZE, Camera, DeviceRect, Scroll, Vec2, WorldRect, ZOOM_STEP, vec2},
    fonts, headcode,
    scene::{MapScene, SceneCell},
};
use operate::Operate;
use overlay::Lettering;
use pointer::Press;
pub use pointer::{Hover, MapEvent};

/// why: room for several zooms of every art file in use, and no more.
pub const CACHE_BUDGET: usize = 32 * 1024 * 1024;
const LINE_HEIGHT: f32 = 1.3;
/// why: each glyph is a bitmap, so a size without a limit runs out of memory. In points.
pub const MAX_LABEL_SIZE: f64 = 1024.0;
/// why: a label's point size is given in RailOS pixels, two world pixels each.
const POINT_TO_PIXEL: f64 = 2.0;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Art {
        art: ArtId,
        width: i32,
        height: i32,
    },
    Headcode {
        svg: String,
    },
    Letters {
        lettering: Lettering,
        text: String,
        turn: i32,
        scale: u64,
    },
}

/// What the last frame painted, for tests and measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Painted {
    pub frames: u64,
    pub cells: usize,
    /// The lines of text the labels came to, without empty ones.
    pub label_lines: usize,
    pub headcodes: usize,
    pub trains: usize,
    pub long_refs: usize,
    pub cache_bytes: usize,
}

/// What the next frame frames, once the canvas has a size.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Framing {
    /// The railway's home view, if it has one.
    Home,
    Whole,
}

pub struct MapView {
    scene: Arc<MapScene>,
    art: Arc<ArtLibrary>,
    camera: Camera,
    /// Where the canvas was last painted, in window points.
    bounds: Bounds<Pixels>,
    framing: Option<Framing>,
    press: Option<Press>,
    /// Where the pointer is, while it is over the map.
    pointer: Option<Point<Pixels>>,
    hover: Option<Hover>,
    /// A cell to bring to the middle once the map has been laid out.
    centre_next: Option<Cell>,
    operate: Operate,
    signals_on_right: bool,
    cache: Cache<Key, Arc<RenderImage>>,
    palette: Option<Palette>,
    painted: Painted,
}

impl MapView {
    pub fn new(scene: Arc<MapScene>, art: Arc<ArtLibrary>) -> Self {
        Self {
            scene,
            art,
            camera: Camera::default(),
            bounds: Bounds::default(),
            // why: the viewport's size is only known once the canvas is laid out.
            framing: Some(Framing::Home),
            press: None,
            pointer: None,
            hover: None,
            centre_next: None,
            operate: Operate::default(),
            signals_on_right: false,
            cache: Cache::new(CACHE_BUDGET),
            palette: None,
            painted: Painted::default(),
        }
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub fn scene(&self) -> &MapScene {
        &self.scene
    }

    pub fn painted(&self) -> Painted {
        self.painted
    }

    pub fn set_scene(&mut self, scene: Arc<MapScene>, cx: &mut Context<Self>) {
        self.scene = scene;
        self.framing = Some(Framing::Home);
        // why: the art is placed by where its cell comes in the scene.
        self.operate.swaps.clear();
        self.operate.crossings.clear();
        self.swap_art();
        self.swap_crossings();
        cx.notify();
    }

    pub fn set_camera(&mut self, camera: Camera, cx: &mut Context<Self>) {
        self.framing = None;
        self.change(|current, _| *current = camera, cx);
    }

    pub fn fit_to_view(&mut self, cx: &mut Context<Self>) {
        self.framing = Some(Framing::Whole);
        cx.notify();
    }

    /// The railway's home view, or without one the whole railway.
    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        self.framing = Some(Framing::Home);
        cx.notify();
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.zoom_by_step(ZOOM_STEP, cx);
    }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.zoom_by_step(-ZOOM_STEP, cx);
    }

    fn zoom_by_step(&mut self, step: f64, cx: &mut Context<Self>) {
        self.change(
            |camera, viewport| {
                let centre = vec2(viewport.x / 2.0, viewport.y / 2.0);
                camera.zoom_to(camera.zoom() + step, centre);
            },
            cx,
        );
    }

    /// Redraws only if the camera moved, so a still map costs nothing.
    fn change(&mut self, act: impl FnOnce(&mut Camera, Vec2), cx: &mut Context<Self>) {
        let before = self.camera;
        let viewport = self.viewport();
        act(&mut self.camera, viewport);
        if self.camera != before {
            cx.notify();
        }
    }

    fn viewport(&self) -> Vec2 {
        vec2(
            f64::from(f32::from(self.bounds.size.width)),
            f64::from(f32::from(self.bounds.size.height)),
        )
    }

    fn local(&self, position: Point<Pixels>) -> Vec2 {
        let local = position - self.bounds.origin;
        vec2(f64::from(f32::from(local.x)), f64::from(f32::from(local.y)))
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let scroll = match event.delta {
            ScrollDelta::Lines(lines) => Scroll::Lines(f64::from(lines.y)),
            ScrollDelta::Pixels(pixels) => Scroll::Pixels(f64::from(f32::from(pixels.y))),
        };
        let anchor = self.local(event.position);
        self.change(|camera, _| camera.zoom_by(scroll.zoom_factor(), anchor), cx);
    }

    fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let factor = 1.0 + f64::from(event.delta);
        let anchor = self.local(event.position);
        self.change(|camera, _| camera.zoom_by(factor, anchor), cx);
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.bounds = bounds;
        let size = self.viewport();
        let viewport_middle = vec2(size.x / 2.0, size.y / 2.0);
        if let Some(framing) = self.framing.take() {
            let viewport = self.viewport();
            match self.scene.home.filter(|_| framing == Framing::Home) {
                Some(home) => self.camera.frame(
                    WorldRect {
                        left: home.left * CELL_SIZE,
                        top: -home.top * CELL_SIZE,
                        right: home.right * CELL_SIZE,
                        bottom: -home.bottom * CELL_SIZE,
                    },
                    viewport,
                ),
                None => self.camera.fit(self.scene.bounds(), viewport),
            }
        }
        if let Some(cell) = self.centre_next.take() {
            let at = self
                .camera
                .grid_to_screen(f64::from(cell.gx), f64::from(cell.gy));
            self.camera
                .pan_by(vec2(viewport_middle.x - at.x, viewport_middle.y - at.y));
        }
        // why: a zoom can change what a forgotten crossing shows.
        self.swap_crossings();
        self.tick(cx.background_executor().now());

        let theme = cx.theme();
        let palette = Palette {
            rail: opaque(theme.foreground),
            platform: opaque(theme.muted_foreground),
        };
        if self.palette != Some(palette) {
            self.palette = Some(palette);
            for image in self.cache.clear() {
                let _ = window.drop_image(image);
            }
        }

        self.cache.begin_frame();
        let mask = ContentMask { bounds };
        let (cells, label_lines, headcodes, (trains, long_refs)) =
            window.with_content_mask(Some(mask), |window| {
                let cells = self.paint_cells(palette, window);
                let label_lines = self.paint_labels(window, cx);
                let headcodes = self.paint_headcodes(window, cx);
                let trains = self.paint_operate(window, cx);
                (cells, label_lines, headcodes, trains)
            });
        for image in self.cache.trim() {
            // why: the only failure is an image that was never uploaded, which needs no dropping.
            let _ = window.drop_image(image);
        }
        self.painted = Painted {
            frames: self.painted.frames + 1,
            cells,
            label_lines,
            headcodes,
            trains,
            long_refs,
            cache_bytes: self.cache.bytes(),
        };
        // why: frames are asked for only while a train can be seen to move.
        if self.trains_moving() {
            window.request_animation_frame();
        } else {
            self.await_arrival(cx);
        }
    }

    fn origin(&self) -> Vec2 {
        vec2(
            f64::from(f32::from(self.bounds.origin.x)),
            f64::from(f32::from(self.bounds.origin.y)),
        )
    }

    /// The art of the scene's cell at `at`: its own unless something is drawn
    /// in its place, which comes second, bottom first.
    fn arts_of(&self, at: usize, cell: &SceneCell) -> (Option<ArtId>, Arc<[ArtId]>) {
        if let Some(stack) = self.operate.swaps.get(&at) {
            return (None, stack.clone());
        }
        let own = match self.operate.crossings.get(&at) {
            Some(&crossing) => crossing,
            None => Some(cell.art),
        };
        (own, Arc::default())
    }

    /// The files painted on a cell, bottom first.
    pub fn art_at(&self, x: i32, y: i32) -> Vec<&'static str> {
        self.scene
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| (cell.x, cell.y) == (x, y))
            .flat_map(|(at, cell)| {
                let (own, over) = self.arts_of(at, cell);
                let mut arts = Vec::from_iter(own);
                arts.extend_from_slice(&over);
                arts
            })
            .filter_map(|art| self.art.name(art))
            .collect()
    }

    fn paint_cells(&mut self, palette: Palette, window: &mut Window) -> usize {
        let scale = f64::from(window.scale_factor());
        let origin = self.origin();
        let visible = self.camera.visible_cells(self.viewport());
        let mut painted = 0;
        // why: held apart so that the cache can be filled while the cells are walked.
        let scene = self.scene.clone();
        for (at, cell) in scene.cells.iter().enumerate() {
            if !visible.contains(cell.x, cell.y) {
                continue;
            }
            let rect = self.camera.cell_rect(cell.x, cell.y, origin, scale);
            let (own, over) = self.arts_of(at, cell);
            for art in own.into_iter().chain(over.iter().copied()) {
                let key = Key::Art {
                    art,
                    width: rect.width,
                    height: rect.height,
                };
                let image = match self.cache.get(&key) {
                    Some(image) => image,
                    None => {
                        let Some(image) =
                            bake(&self.art, art, rect, palette, self.signals_on_right)
                        else {
                            continue;
                        };
                        let bytes = image.as_bytes(0).map_or(0, <[u8]>::len);
                        self.cache.insert(key, image.clone(), bytes);
                        image
                    }
                };
                paint_at(image, rect, window);
            }
            painted += 1;
        }
        painted
    }

    fn paint_labels(&self, window: &mut Window, cx: &mut App) -> usize {
        let zoom = self.camera.zoom();
        let viewport = self.viewport();
        let foreground = cx.theme().foreground;
        let mut painted = 0;
        for label in &self.scene.labels {
            let Some(size) = label_size(label.point_size, zoom) else {
                continue;
            };
            let lines = lines_of(&label.text);
            let line_height = size * LINE_HEIGHT;
            let half_height = line_height * lines.len() as f32 / 2.;
            let at = self.camera.grid_to_screen(label.x, label.y);
            let reach = f64::from(half_height);
            // why: a label runs rightwards, so one starting left of the view may still reach into it.
            if at.x > viewport.x || at.y - reach > viewport.y || at.y + reach < 0.0 {
                continue;
            }
            let colour = label.color.map_or(foreground, |Rgb(r, g, b)| {
                rgb(u32::from_be_bytes([0, r, g, b])).into()
            });
            let mut face = font(fonts::UI_FAMILY);
            if label.bold {
                face = face.bold();
            }
            if label.italic {
                face = face.italic();
            }
            let middle = self.bounds.origin + point(px(at.x as f32), px(at.y as f32));
            let mut width = px(0.);
            for (i, text) in lines.into_iter().enumerate() {
                if text.is_empty() {
                    continue;
                }
                let run = TextRun {
                    len: text.len(),
                    font: face.clone(),
                    color: colour,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(
                    SharedString::from(text.to_owned()),
                    px(size),
                    &[run],
                    None,
                );
                let origin = middle + point(px(0.), px(line_height * i as f32 - half_height));
                // why: a glyph the system cannot draw loses its label, not the map.
                let _ = line.paint(origin, px(line_height), TextAlign::Left, None, window, cx);
                width = width.max(line.width());
                painted += 1;
            }
            // why: the web app's lines, an eighth of the point size and never under a world pixel. They go on the whole block, not on each line of text.
            let thick = (size / 16.).max(zoom as f32);
            let mut rule = |offset: f32| {
                let corner = middle + point(px(0.), px(offset - thick / 2.));
                let bounds = Bounds::new(corner, gpui_kit::size(width, px(thick)));
                window.paint_quad(fill(bounds, colour));
            };
            if label.strikethrough {
                rule(0.);
            }
            if label.underline {
                rule(half_height - thick);
            }
        }
        painted
    }

    fn paint_headcodes(&mut self, window: &mut Window, cx: &mut App) -> usize {
        let scale = f64::from(window.scale_factor());
        let origin = self.origin();
        let viewport = self.viewport();
        let zoom = self.camera.zoom();
        let renderer = cx.svg_renderer();
        let mut painted = 0;
        for code in &self.scene.headcodes {
            let at = self.camera.grid_to_screen(code.x, code.y);
            let reach = CELL_SIZE * 2.0 * zoom;
            if at.x < -reach
                || at.y < -reach
                || at.x > viewport.x + reach
                || at.y > viewport.y + reach
            {
                continue;
            }
            let plate = headcode::plate(&code.text, code.degrees, code.fill, zoom * scale);
            let (width, height) = (plate.width, plate.height);
            let key = Key::Headcode {
                svg: plate.svg.clone(),
            };
            let image = match self.cache.get(&key) {
                Some(image) => image,
                None => {
                    let Some(image) = headcode::rasterise(&renderer, &plate) else {
                        continue;
                    };
                    let bytes = image.as_bytes(0).map_or(0, <[u8]>::len);
                    self.cache.insert(key, image.clone(), bytes);
                    image
                }
            };
            let centre = |screen: f64, start: f64| ((start + screen) * scale + 0.5).floor() as i32;
            let rect = DeviceRect {
                x: centre(at.x, origin.x) - width / 2,
                y: centre(at.y, origin.y) - height / 2,
                width,
                height,
            };
            paint_at(image, rect, window);
            painted += 1;
        }
        painted
    }
}

/// The size a label is painted at, in points, or `None` if it cannot be.
pub fn label_size(point_size: f32, zoom: f64) -> Option<f32> {
    let size = f64::from(point_size) * POINT_TO_PIXEL * zoom;
    (size.is_finite() && size > 0.0).then_some(size.min(MAX_LABEL_SIZE) as f32)
}

/// The lines of a label, with any of the three line breaks a file may hold.
fn lines_of(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some((line, after)) = rest.split_once(['\r', '\n']) {
        lines.push(line);
        let crlf = rest
            .get(line.len()..)
            .is_some_and(|at| at.starts_with("\r\n"));
        rest = if crlf {
            after.get(1..).unwrap_or_default()
        } else {
            after
        };
    }
    lines.push(rest);
    lines
}

fn opaque(colour: Hsla) -> Rgb {
    let colour = Rgba::from(colour);
    let byte = |channel: f32| (channel * 255. + 0.5) as u8;
    Rgb(byte(colour.r), byte(colour.g), byte(colour.b))
}

fn bake(
    art: &ArtLibrary,
    id: ArtId,
    rect: DeviceRect,
    palette: Palette,
    signals_on_right: bool,
) -> Option<Arc<RenderImage>> {
    let width = u32::try_from(rect.width).ok()?;
    let height = u32::try_from(rect.height).ok()?;
    let sprite = art.sprite(id)?;
    let lie = art
        .name(id)
        .filter(|_| signals_on_right)
        .and_then(signal_track_lie);
    let pixels = match lie {
        Some(lie) => sprite.flipped(lie).bake(width, height, palette),
        None => sprite.bake(width, height, palette),
    };
    let buffer = RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buffer)])))
}

/// Paints an image one to one with the device's pixels.
fn paint_at(image: Arc<RenderImage>, rect: DeviceRect, window: &mut Window) {
    let scale = window.scale_factor();
    let points = |device: i32| px(device as f32 / scale);
    let bounds = Bounds::new(
        point(points(rect.x), points(rect.y)),
        size(points(rect.width), points(rect.height)),
    );
    // why: fails only for an image with no frame, and ours have one.
    let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
}

impl Render for MapView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let dragging = self.press.is_some_and(|press| press.panning);
        let map = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                view.update(cx, |this, cx| this.paint(bounds, window, cx));
                // why: a drag carries on when the pointer leaves the map.
                let moved = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moved.update(cx, |this, cx| this.drag_to(event, cx));
                    }
                });
                let released = view.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        released.update(cx, |this, cx| this.release(event, cx));
                    }
                });
            },
        )
        .size_full();

        div()
            .id("map")
            .size_full()
            .overflow_hidden()
            .bg(cx.theme().background)
            .when(dragging, |this| this.cursor_grabbing())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::point_at))
            .on_hover(cx.listener(Self::pointer_left))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .child(map)
    }
}
