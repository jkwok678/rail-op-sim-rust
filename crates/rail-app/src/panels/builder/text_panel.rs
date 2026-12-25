//! What the text tool adds, and the steps it keeps to.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read as _,
    path::Path,
    sync::Arc,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use image::{Frame, ImageFormat, RgbaImage};
use rail_core::map::{
    RailMap,
    picture_size::{PICTURE_PIXELS_PER_CELL, picture_size},
    pictures::{PictureImage, PictureType, create_picture_image, is_same_image, picture_bytes},
};
use rail_editor::{
    Editor,
    pixel_step::PIXEL_STEPS,
    tools::{Tool, text::LabelKind},
};
use smallvec::smallvec;

use super::toolbar::ToolbarPlace;
use crate::{map_view::MapView, shell::AppModel};

/// How far right of the toolbar the panel starts.
const OFFSET_FROM_TOOLBAR: Pixels = px(56.);
const WIDTH: Pixels = px(224.);
const THUMB_SIDE: u32 = 64;
const THUMB_BOX: Pixels = px(32.);
const MAX_PIXELS: f64 = 100_000_000.0;
/// why: read at most one byte over the 2 MB limit so an oversized file is refused without loading it all.
const MAX_PICTURE_BYTES: u64 = 2 * 1024 * 1024;
const NOTHING_SAVED: &str = "Nothing was saved.";

enum Thumb {
    Decoding,
    Failed,
    Ready(Arc<RenderImage>),
}

pub struct TextPanel {
    app: Entity<AppModel>,
    editor: Entity<Editor>,
    map: Entity<MapView>,
    scroll: ScrollHandle,
    thumbnails: BTreeMap<usize, (Arc<PictureImage>, Thumb)>,
    choosing: Task<()>,
    _observe: [Subscription; 3],
}

fn image_key(image: &Arc<PictureImage>) -> usize {
    Arc::as_ptr(image).addr()
}

fn decode_thumbnail(image: &PictureImage) -> Option<Arc<RenderImage>> {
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
    if longest > THUMB_SIDE {
        let shrunk = |side: u32| {
            let side = u64::from(side) * u64::from(THUMB_SIDE) / u64::from(longest);
            u32::try_from(side).unwrap_or(THUMB_SIDE).max(1)
        };
        decoded =
            image::imageops::thumbnail(&decoded, shrunk(decoded.width()), shrunk(decoded.height()));
    }
    let (width, height) = decoded.dimensions();
    let mut pixels = decoded.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buffer)])))
}

fn read_picture_file(path: &Path) -> Result<PictureImage, String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_PICTURE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    create_picture_image(&name, &bytes).map_err(|error| error.0)
}

/// why: the chosen picture is on no map until its first click, and must be seen before that.
fn pictures_to_offer(map: &RailMap, chosen: Option<&Arc<PictureImage>>) -> Vec<Arc<PictureImage>> {
    let mut images = map.picture_images();
    if let Some(chosen) = chosen
        && !images.iter().any(|image| is_same_image(image, chosen))
    {
        images.push(Arc::clone(chosen));
    }
    images
}

fn is_save_problem(problem: Option<&SharedString>) -> bool {
    problem.is_some_and(|message| message.starts_with(NOTHING_SAVED))
}

fn choice_button(id: SharedString, label: impl Into<SharedString>, selected: bool) -> Button {
    let button = Button::new(id)
        .xsmall()
        .label(label.into())
        .selected(selected)
        .toggled(selected);
    if selected {
        button.secondary()
    } else {
        button.ghost()
    }
}

fn step_id(step: Option<u8>) -> SharedString {
    match step {
        None => "pixel-step-free".into(),
        Some(value) => format!("pixel-step-{value}").into(),
    }
}

impl TextPanel {
    pub fn new(
        app: Entity<AppModel>,
        map: Entity<MapView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = app.read(cx).editor().clone();
        let observe = [
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.observe(&app, |_, _, cx| cx.notify()),
            cx.observe_global::<ToolbarPlace>(|_, cx| cx.notify()),
        ];
        Self {
            app,
            editor,
            map,
            scroll: ScrollHandle::new(),
            thumbnails: BTreeMap::new(),
            choosing: Task::ready(()),
            _observe: observe,
        }
    }

    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a picture".into()),
        });
        self.choosing = cx.spawn_in(window, async move |this, cx| {
            let chosen = match paths.await {
                Ok(Ok(Some(mut list))) => Ok(list.pop()),
                Ok(Err(error)) => Err(error.to_string()),
                Ok(Ok(None)) | Err(_) => Ok(None),
            };
            let loaded = match chosen {
                Ok(None) => return,
                Err(error) => Err(error),
                Ok(Some(path)) => {
                    cx.background_spawn(async move { read_picture_file(&path) })
                        .await
                }
            };
            let _ = this.update(cx, |this, cx| match loaded {
                Ok(image) => {
                    // why: the tool may have been put down while the file was read.
                    let image = Arc::new(image);
                    this.editor.update(cx, |editor, cx| {
                        if editor.tool() == Tool::Text && editor.label.kind == LabelKind::Picture {
                            editor.set_picture(Some(image));
                            cx.notify();
                        }
                    });
                    this.app.update(cx, |app, cx| {
                        if !is_save_problem(app.problem()) {
                            app.set_problem(None, cx);
                        }
                    });
                }
                Err(message) => {
                    this.app.update(cx, |app, cx| {
                        app.set_problem(Some(message.into()), cx);
                    });
                }
            });
        });
    }

    fn prune_thumbnails(&mut self, used: &BTreeSet<usize>, window: &mut Window) {
        self.thumbnails.retain(|key, (_, state)| {
            let keep = used.contains(key);
            if !keep && let Thumb::Ready(image) = state {
                let _ = window.drop_image(image.clone());
            }
            keep
        });
    }

    fn ensure_thumbnail(&mut self, image: &Arc<PictureImage>, cx: &mut Context<Self>) {
        let key = image_key(image);
        if self.thumbnails.contains_key(&key) {
            return;
        }
        self.thumbnails
            .insert(key, (Arc::clone(image), Thumb::Decoding));
        let source = Arc::clone(image);
        let work = cx.background_spawn({
            let source = Arc::clone(&source);
            async move { decode_thumbnail(&source) }
        });
        cx.spawn(async move |this, cx| {
            let decoded = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some((held, state)) = this.thumbnails.get_mut(&key)
                    && Arc::ptr_eq(held, &source)
                {
                    *state = decoded.map_or(Thumb::Failed, Thumb::Ready);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn render_picture_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (images, chosen) = {
            let editor = self.editor.read(cx);
            let chosen = editor.label.picture.clone();
            let images = pictures_to_offer(editor.map(), chosen.as_ref());
            (images, chosen)
        };
        let used: BTreeSet<usize> = images.iter().map(image_key).collect();
        self.prune_thumbnails(&used, window);
        for image in &images {
            self.ensure_thumbnail(image, cx);
        }

        let border = cx.theme().border;
        let muted = cx.theme().muted_foreground;
        let list = (!images.is_empty()).then(|| {
            let rows = images.iter().enumerate().map(|(index, image)| {
                let is_chosen = chosen
                    .as_ref()
                    .is_some_and(|picked| is_same_image(image, picked));
                let thumb = match self.thumbnails.get(&image_key(image)) {
                    Some((_, Thumb::Ready(rendered))) => Some(
                        img(ImageSource::Render(rendered.clone()))
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .into_any_element(),
                    ),
                    Some((_, Thumb::Decoding | Thumb::Failed)) | None => None,
                };
                let name = image.name().to_owned();
                let picked = Arc::clone(image);
                let editor = self.editor.clone();
                let button = Button::new(SharedString::from(format!("picture-choice-{index}")))
                    .h(px(40.))
                    .w_full()
                    .justify_start()
                    .px_2()
                    .selected(is_chosen)
                    .toggled(is_chosen)
                    .accessibility_label(name.clone())
                    .tooltip(name.clone())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .min_w_0()
                            .child(
                                div()
                                    .flex_none()
                                    .size(THUMB_BOX)
                                    .border_1()
                                    .border_color(border)
                                    .overflow_hidden()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .children(thumb),
                            )
                            .child(div().flex_1().min_w_0().truncate().child(name)),
                    )
                    .on_click(move |_, _, cx| {
                        editor.update(cx, |editor, cx| {
                            editor.set_picture(Some(Arc::clone(&picked)));
                            cx.notify();
                        });
                    });
                if is_chosen {
                    button.secondary()
                } else {
                    button.ghost()
                }
            });
            div()
                .id("picture-list")
                .max_h(window.viewport_size().height * 0.4)
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .flex()
                .flex_col()
                .gap_0p5()
                .children(rows)
        });

        let has_chosen = chosen.is_some();
        let hint = if has_chosen {
            "Click the map to place its top left corner. Press Escape to stop."
        } else {
            "Choose a picture to place on the map."
        };
        let editor = self.editor.clone();
        let clear = has_chosen.then(|| {
            Button::new("picture-clear")
                .ghost()
                .xsmall()
                .label("Clear")
                .accessibility_label("Clear picture")
                .on_click(move |_, _, cx| {
                    editor.update(cx, |editor, cx| {
                        editor.set_picture(None);
                        cx.notify();
                    });
                })
        });

        div()
            .flex()
            .flex_col()
            .gap_2()
            .children(list)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("choose-picture")
                            .outline()
                            .xsmall()
                            .label("Choose a file\u{2026}")
                            .accessibility_label("Choose a file\u{2026}")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_file(window, cx);
                            })),
                    )
                    .children(clear),
            )
            .child(
                div()
                    .id("picture-hint")
                    .aria_label(hint)
                    .text_color(muted)
                    .child(hint)
                    .test_support(),
            )
    }

    fn render_kind_choices(&self, current: LabelKind, cx: &App) -> Div {
        let kinds = [
            (LabelKind::Text, "label-kind-text", "Text"),
            (LabelKind::Picture, "label-kind-picture", "Picture"),
        ];
        let buttons = kinds.into_iter().map(|(kind, id, label)| {
            let editor = self.editor.clone();
            choice_button(id.into(), label, kind == current)
                .accessibility_label(label)
                .on_click(move |_, _, cx| {
                    editor.update(cx, |editor, cx| {
                        editor.set_label_kind(kind);
                        cx.notify();
                    });
                })
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child("Add"),
            )
            .child(div().flex().gap_1().children(buttons))
    }

    fn render_step_choices(&self, current: Option<u8>, cx: &App) -> Div {
        let steps = std::iter::once((None, "Free".to_owned()))
            .chain(PIXEL_STEPS.into_iter().map(|s| (Some(s), s.to_string())));
        let buttons = steps.map(|(step, label)| {
            let editor = self.editor.clone();
            choice_button(step_id(step), label.clone(), step == current)
                .accessibility_label(label)
                .on_click(move |_, _, cx| {
                    editor.update(cx, |editor, cx| {
                        editor.label.step = step;
                        cx.notify();
                    });
                })
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child("Step in pixels, 16 to a cell"),
            )
            .child(div().flex().flex_wrap().gap_1().children(buttons))
    }
}

impl Render for TextPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (tool, kind, step) = {
            let editor = self.editor.read(cx);
            (editor.tool(), editor.label.kind, editor.label.step)
        };
        if tool != Tool::Text || kind != LabelKind::Picture {
            self.prune_thumbnails(&BTreeSet::new(), window);
        }
        if tool != Tool::Text {
            return Empty.into_any_element();
        }
        let toolbar = ToolbarPlace::shown(&self.map, cx);
        let picture_list = if kind == LabelKind::Picture {
            Some(self.render_picture_list(window, cx))
        } else {
            None
        };
        let kind_choices = self.render_kind_choices(kind, cx);
        let step_choices = self.render_step_choices(step, cx);
        let theme = cx.theme();
        div()
            .id("text-panel")
            .aria_label("Text and pictures")
            .absolute()
            .left(toolbar.x + OFFSET_FROM_TOOLBAR)
            .top(toolbar.y)
            .occlude()
            .w(WIDTH)
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background.opacity(0.95))
            .text_xs()
            .shadow_sm()
            .child(kind_choices)
            .children(picture_list)
            .child(step_choices)
            .test_support()
            .into_any_element()
    }
}
