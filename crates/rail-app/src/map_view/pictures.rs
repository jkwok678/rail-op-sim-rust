//! Pictures behind the track: decoding them once, and painting them.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use gpui_kit::{
    App, AppContext as _, BorderStyle, Bounds, Context, Corners, Pixels, RenderImage, SharedString,
    TextAlign, TextRun, Window, component::ActiveTheme as _, font, point, px, quad, size,
};
use image::{Frame, ImageFormat, RgbaImage};
use rail_core::{
    map::{
        picture_size::{PICTURE_PIXELS_PER_CELL, picture_size},
        pictures::{PictureImage, PictureType, picture_bytes},
    },
    timetable::Cell,
};
use rail_editor::marks::{GestureMarks, LabelRef};
use smallvec::smallvec;

use super::{HALF, LINE_HEIGHT, MapView, fade};
use crate::{camera::CELL_SIZE, fonts, scene::MapScene};

/// why: a graphics card refuses a texture larger than its limit, and nearly all of them take this.
const MAX_SIDE: u32 = 8192;
/// why: 2 MB of plain colour can unpack to many GB. This many take 400 MB.
const MAX_PIXELS: f64 = 100_000_000.0;
/// why: the name comes from a file and has no limit.
const MAX_NAME: usize = 60;

enum State {
    Decoding,
    Failed,
    Ready {
        full: Arc<RenderImage>,
        /// Made when the picture is first shown half there.
        half: Option<Arc<RenderImage>>,
    },
}

/// The decoded images of the pictures on the map, by the address of their data,
/// which each entry keeps alive.
#[derive(Default)]
pub(super) struct Pictures {
    decoded: BTreeMap<usize, (Arc<PictureImage>, State)>,
}

fn key(image: &Arc<PictureImage>) -> usize {
    Arc::as_ptr(image).addr()
}

fn rendered(width: u32, height: u32, pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buffer = RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buffer)])))
}

/// The picture as BGRA, shrunk if a graphics card would refuse it.
fn decode(image: &PictureImage) -> Option<Arc<RenderImage>> {
    let cells = picture_size(image);
    if cells.width * cells.height * PICTURE_PIXELS_PER_CELL * PICTURE_PIXELS_PER_CELL > MAX_PIXELS {
        return None;
    }
    let format = match image.kind() {
        PictureType::Bmp => ImageFormat::Bmp,
        PictureType::Gif => ImageFormat::Gif,
        PictureType::Jpeg => ImageFormat::Jpeg,
        PictureType::Png => ImageFormat::Png,
    };
    let mut decoded = image::load_from_memory_with_format(&picture_bytes(image)?, format)
        .ok()?
        .into_rgba8();
    let longest = decoded.width().max(decoded.height());
    if longest > MAX_SIDE {
        let shrunk = |side: u32| {
            let side = u64::from(side) * u64::from(MAX_SIDE) / u64::from(longest);
            u32::try_from(side).unwrap_or(MAX_SIDE).max(1)
        };
        let (width, height) = (shrunk(decoded.width()), shrunk(decoded.height()));
        decoded = image::imageops::thumbnail(&decoded, width, height);
    }
    let (width, height) = decoded.dimensions();
    let mut pixels = decoded.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    rendered(width, height, pixels)
}

fn halved(full: &RenderImage) -> Option<Arc<RenderImage>> {
    let pixels = full.size(0);
    let width = u32::try_from(i32::from(pixels.width)).ok()?;
    let height = u32::try_from(i32::from(pixels.height)).ok()?;
    let mut bytes = full.as_bytes(0)?.to_vec();
    fade(&mut bytes, HALF);
    rendered(width, height, bytes)
}

/// Where a picture goes and how large it is, in cells.
#[derive(Clone, Copy)]
struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl MapView {
    fn picture_bounds(&self, place: Place) -> Bounds<Pixels> {
        let at = self.camera.grid_to_screen(place.x, place.y);
        let scale = CELL_SIZE * self.camera.zoom();
        Bounds::new(
            self.bounds.origin + point(px(at.x as f32), px(at.y as f32)),
            size(
                px((place.width * scale) as f32),
                px((place.height * scale) as f32),
            ),
        )
    }

    fn start_decoding(&mut self, image: &Arc<PictureImage>, cx: &mut Context<Self>) {
        let at = key(image);
        if self.pictures.decoded.contains_key(&at) {
            return;
        }
        self.pictures
            .decoded
            .insert(at, (image.clone(), State::Decoding));
        let source = image.clone();
        let work = cx.background_spawn({
            let source = source.clone();
            async move { decode(&source) }
        });
        cx.spawn(async move |this, cx| {
            let full = work.await;
            // why: fails only once the map has gone.
            let _ = this.update(cx, |this, cx| {
                // why: the picture may have left the map while it was being decoded.
                if let Some((held, state)) = this.pictures.decoded.get_mut(&at)
                    && Arc::ptr_eq(held, &source)
                {
                    *state = full.map_or(State::Failed, |full| State::Ready { full, half: None });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Frees what is no longer on the map.
    fn keep_decoded(&mut self, used: &BTreeSet<usize>, window: &mut Window) {
        self.pictures.decoded.retain(|at, (_, state)| {
            let keep = used.contains(at);
            if !keep && let State::Ready { full, half } = state {
                for image in [Some(full), half.as_mut()].into_iter().flatten() {
                    // why: fails only for an image never uploaded, which needs no dropping.
                    let _ = window.drop_image(image.clone());
                }
            }
            keep
        });
    }

    /// Paints one picture and says whether there was anything of it to show.
    fn paint_picture(
        &mut self,
        image: &Arc<PictureImage>,
        place: Place,
        faint: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let bounds = self.picture_bounds(place);
        let failed = matches!(
            self.pictures.decoded.get(&key(image)),
            Some((_, State::Failed))
        );
        // why: a box as large as its name, so an unreadable picture can still be seen.
        if !failed && !bounds.intersects(&self.bounds) {
            return false;
        }
        let Some((_, state)) = self.pictures.decoded.get_mut(&key(image)) else {
            return false;
        };
        match state {
            State::Decoding => false,
            State::Failed => {
                self.paint_unreadable(image.name(), bounds, faint, window, cx);
                true
            }
            State::Ready { full, half } => {
                let shown = if faint {
                    if half.is_none() {
                        *half = halved(full);
                    }
                    half.clone()
                } else {
                    Some(full.clone())
                };
                shown.is_some_and(|shown| {
                    window
                        .paint_image(bounds, bounds, Corners::default(), shown, 0, false)
                        .is_ok()
                })
            }
        }
    }

    fn paint_unreadable(
        &self,
        name: &str,
        place: Bounds<Pixels>,
        faint: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let zoom = self.camera.zoom();
        let world = |length: f64| px((length * zoom) as f32);
        let colour = cx
            .theme()
            .muted_foreground
            .opacity(if faint { 0.5 } else { 1.0 });
        let text: String = name.chars().take(MAX_NAME).collect();
        let size_of_text = world(CELL_SIZE / 2.0);
        let run = TextRun {
            len: text.len(),
            font: font(fonts::UI_FAMILY),
            color: colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window
                .text_system()
                .shape_line(SharedString::from(text), size_of_text, &[run], None);
        let padding = world(CELL_SIZE / 4.0);
        let line_height = size_of_text * LINE_HEIGHT;
        let width = line.width() + padding * 2.;
        let height = world(CELL_SIZE).max(line_height + padding * 2.);
        window.paint_quad(quad(
            Bounds::new(place.origin, size(width, height)),
            px(0.),
            gpui_kit::transparent_black(),
            world(1.0),
            colour,
            BorderStyle::Solid,
        ));
        let origin = place.origin + point(padding, padding);
        // why: a glyph the system cannot draw loses the name, not the map.
        let _ = line.paint(origin, line_height, TextAlign::Left, None, window, cx);
    }

    /// The pictures of the map, one being dragged where it is shown, and one about
    /// to be placed. Says how many showed.
    pub(super) fn paint_pictures(
        &mut self,
        scene: &MapScene,
        marks: &GestureMarks,
        held: Option<&(Arc<MapScene>, Cell)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let chosen = self
            .edit
            .as_ref()
            .and_then(|edit| edit.editor.read(cx).label.picture.clone());
        let ghost = marks.picture_ghost.as_ref();
        let images: Vec<Arc<PictureImage>> = scene
            .pictures
            .iter()
            .chain(held.iter().flat_map(|(scene, _)| &scene.pictures))
            .map(|picture| picture.image.clone())
            // why: a chosen picture is decoded once, not at each visit of the pointer.
            .chain(ghost.map(|(image, _)| image.clone()))
            .chain(chosen)
            .collect();
        let used = images.iter().map(key).collect();
        self.keep_decoded(&used, window);
        for image in &images {
            self.start_decoding(image, cx);
        }
        let mut painted = 0;
        for picture in &scene.pictures {
            let (x, y) = match marks.moved {
                Some((LabelRef::Picture(id), to)) if id == picture.id => (to.x, to.y),
                _ => (picture.x, picture.y),
            };
            let place = Place {
                x,
                y,
                width: picture.width,
                height: picture.height,
            };
            painted += usize::from(self.paint_picture(&picture.image, place, false, window, cx));
        }
        if let Some((image, at)) = ghost {
            let size = picture_size(image);
            let place = Place {
                x: at.x,
                y: at.y,
                width: size.width,
                height: size.height,
            };
            self.paint_picture(image, place, true, window, cx);
        }
        painted
    }

    pub(super) fn paint_held_pictures(
        &mut self,
        scene: &MapScene,
        at: Cell,
        window: &mut Window,
        cx: &mut App,
    ) {
        for picture in &scene.pictures {
            let place = Place {
                x: picture.x + f64::from(at.gx),
                y: picture.y + f64::from(at.gy),
                width: picture.width,
                height: picture.height,
            };
            self.paint_picture(&picture.image, place, true, window, cx);
        }
    }
}
