//! Composing map images and the window controls for saving an image and setting the home view.

#![cfg(test)]

mod common;

use std::sync::Arc;

use common::*;
use gpui_kit::{Entity, SharedString, TestAppContext, VisualTestContext, test::TestWindowExt as _};
use image::{ImageEncoder as _, ImageFormat, RgbImage, codecs::png::PngEncoder};
use rail_app::{
    art::ArtLibrary,
    camera::{Camera, vec2},
    commands::{Command, Run},
    map_image::{self, Content, ImageError, ImageKind, Request},
    menus::{self, MenuState},
    railway::Source,
    shell::Shell,
};
use rail_core::{
    elements::Font,
    map::{
        RailMap,
        pictures::{PictureImage, PictureType},
    },
    track::{Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_session::{
    documents::{SCENARIOS, load_scenario},
    file_stamp::FileTime,
    saves::AppMode,
};
use rail_sim::{
    engine::{Engine, EngineOptions},
    types::SimCommand,
};

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn solid_png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for _ in 0..(width * height) {
        pixels.extend_from_slice(&rgb);
    }
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&pixels, width, height, image::ExtendedColorType::Rgb8)
        .unwrap();
    bytes
}

fn subtype(kind: TrackKind, name: &str) -> Subtype {
    Subtype::of_kind(kind)
        .into_iter()
        .find(|s| s.as_str() == name)
        .unwrap()
}

fn track(kind: TrackKind, name: &str) -> TrackData {
    TrackData::with_options(subtype(kind, name), TrackDataOptions::default())
}

fn render(
    art: &Arc<ArtLibrary>,
    map: Arc<RailMap>,
    content: Content,
    signals_on_right: bool,
) -> RgbImage {
    let request = Request {
        map,
        content,
        signals_on_right,
    };
    let composed = map_image::compose(art, &request).unwrap();
    let expected = composed.size();
    let bytes = composed.png().unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let decoded = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .unwrap()
        .into_rgb8();
    assert_eq!(decoded.dimensions(), (expected.width, expected.height));
    decoded
}

fn has_non_white(img: &RgbImage) -> bool {
    img.pixels().any(|p| p.0 != [255, 255, 255])
}

#[test]
fn empty_map_is_refused() {
    let art = Arc::new(ArtLibrary::load().unwrap());
    let request = Request {
        map: Arc::new(RailMap::new()),
        content: Content::Plain,
        signals_on_right: false,
    };
    let result = map_image::compose(&art, &request);
    assert!(matches!(result, Err(ImageError::Empty)));
}

#[test]
fn file_name_formats_date_and_time() {
    let at = FileTime {
        year: 2026,
        month: 12,
        day: 3,
        hour: 4,
        minute: 5,
        second: 6,
    };
    assert_eq!(map_image::file_name(&at), "railway 03-12-2026 04.05.06.png");
}

#[test]
fn real_scenario_renders_all_content_kinds() {
    let art = Arc::new(ArtLibrary::load().unwrap());
    let scenario = SCENARIOS.first().unwrap();
    let (railway, timetable) = load_scenario(scenario, scenario.default_timetable).unwrap();
    let map = Arc::clone(&railway.map);

    let mut engine = Engine::new(EngineOptions::new(
        &map,
        timetable.timetable.as_ref().clone(),
    ))
    .unwrap();
    engine.handle(SimCommand::Run);
    engine.advance(180.0);
    let view = Arc::new(engine.view());

    let plain = render(&art, Arc::clone(&map), Content::Plain, false);
    let grid = render(&art, Arc::clone(&map), Content::Grid, false);
    let directions = render(&art, Arc::clone(&map), Content::Directions, false);
    let operating = render(
        &art,
        Arc::clone(&map),
        Content::Operating {
            view: Arc::clone(&view),
            long_refs: false,
        },
        false,
    );
    let operating_long = render(
        &art,
        Arc::clone(&map),
        Content::Operating {
            view,
            long_refs: true,
        },
        false,
    );

    for img in [&plain, &grid, &directions, &operating, &operating_long] {
        assert!(has_non_white(img));
    }
    assert_ne!(plain.as_raw(), grid.as_raw(), "grid should draw over plain");
    assert_ne!(
        plain.as_raw(),
        operating.as_raw(),
        "operating overlay should differ from plain"
    );
    assert_eq!(plain.dimensions(), grid.dimensions());
}

#[test]
fn directions_and_signals_on_right_change_the_picture() {
    let art = Arc::new(ArtLibrary::load().unwrap());
    let mut map = RailMap::new();
    map.add_track(track(TrackKind::Buffer, "BUFFERLEFT"), 0, 0)
        .unwrap();
    let mid = map
        .add_track(track(TrackKind::Straight, "STRAIGHTH"), 1, 0)
        .unwrap();
    map.add_track(track(TrackKind::Signal, "SIGNALLEFT"), 2, 0)
        .unwrap();
    map.add_track(track(TrackKind::Buffer, "BUFFERRIGHT"), 3, 0)
        .unwrap();
    map.add_preferred_direction(mid, 3, 5);
    let map = Arc::new(map);

    let plain = render(&art, Arc::clone(&map), Content::Plain, false);
    let grid = render(&art, Arc::clone(&map), Content::Grid, false);
    let directions = render(&art, Arc::clone(&map), Content::Directions, false);
    let right = render(&art, Arc::clone(&map), Content::Plain, true);

    assert_ne!(plain.as_raw(), grid.as_raw());
    assert_ne!(plain.as_raw(), directions.as_raw());
    assert_ne!(plain.as_raw(), right.as_raw());
}

#[test]
fn labels_and_pictures_render_and_expand_bounds() {
    let art = Arc::new(ArtLibrary::load().unwrap());
    let mut map = RailMap::new();
    map.add_track(track(TrackKind::Straight, "STRAIGHTH"), 0, 0)
        .unwrap();

    let plain_track = render(&art, Arc::new(map.clone()), Content::Plain, false);

    let mut font = Font::new("sans-serif", 14.0);
    font.bold = Some(true);
    font.italic = Some(true);
    font.underline = Some(true);
    font.strikethrough = Some(true);
    font.color = Some("#c0392b".to_owned());
    map.create_add_text(1.0, 0.0, "Junction\nNorth", font);

    let blue_png = solid_png(64, 32, [0, 80, 220]);
    let picture = Arc::new(PictureImage::new(
        "plan.png",
        PictureType::Png,
        base64_encode(&blue_png),
    ));
    map.add_picture(picture, 2.0, 0.5).unwrap();

    let bad_picture = Arc::new(PictureImage::new(
        "broken.png",
        PictureType::Png,
        base64_encode(b"not a real png"),
    ));
    map.add_picture(bad_picture, 0.0, -2.0).unwrap();

    let composed = render(&art, Arc::new(map), Content::Plain, false);
    assert!(composed.width() > plain_track.width());
    assert!(composed.height() > plain_track.height());
    let has_blue = composed
        .pixels()
        .any(|p| p.0[2] > 180 && p.0[0] < 40 && p.0[1] < 120);
    assert!(has_blue, "embedded picture pixels should be visible");
}

fn open(cx: &mut TestAppContext) -> (Folder, Entity<Shell>, &mut VisualTestContext) {
    start(cx);
    let folder = Folder::new();
    let fake = Fake::default();
    let (shell, cx) = window(&folder.0, Some(&fake), cx);
    cx.update(|_, cx| {
        let app = shell.read(cx).app().clone();
        app.update(cx, |app, cx| app.set_home_open(false, cx));
    });
    frame(cx);
    cx.update(|_, cx| {
        let map = shell.read(cx).map().clone();
        map.update(cx, |map, cx| {
            let size = map.bounds().size;
            let pan = vec2(
                f64::from(f32::from(size.width)) / 2.0,
                f64::from(f32::from(size.height)) / 2.0,
            );
            map.set_camera(Camera::new(1.0, pan), cx);
        });
    });
    frame(cx);
    (folder, shell, cx)
}

fn label(id: &str, cx: &mut VisualTestContext) -> String {
    let id = SharedString::from(id.to_owned());
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

fn tooltip(id: &'static str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.find(id).description().unwrap_or_default().to_owned())
}

fn disabled(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.find(id).disabled() == Some(true))
}

fn image_menu_labels(operating: bool) -> Vec<String> {
    let menus = menus::menu_bar(&MenuState {
        operating,
        ..MenuState::default()
    });
    let file = menus.iter().find(|m| m.name == "File").unwrap();
    file.items
        .iter()
        .find_map(|item| match item {
            gpui_kit::MenuItem::Submenu(sub) if sub.name == map_image::LABEL => Some(
                sub.items
                    .iter()
                    .filter_map(|entry| match entry {
                        gpui_kit::MenuItem::Action { name, .. } => Some(name.to_string()),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap()
}

#[gpui_kit::test]
fn set_home_sets_and_undoes_home_view_and_hides_in_operate_mode(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    assert!(has("go-home", cx));
    assert!(has("set-home", cx));
    assert_eq!(label("set-home", cx), "Set the home view");
    assert!(tooltip("set-home", cx).starts_with("Set the home view ("));
    assert_eq!(label("go-home", cx), "Go to the home view");

    let home = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        cx.read(|cx| shell.read(cx).app().read(cx).editor().read(cx).map().home())
    };
    assert!(home(&shell, cx).is_none());

    click("set-home", cx);
    let saved = home(&shell, cx);
    assert!(saved.is_some());

    cx.dispatch_action(Run(Command::Key(rail_session::shortcuts::ShortcutId::Undo)));
    frame(cx);
    assert!(home(&shell, cx).is_none());

    let scenario = SCENARIOS.first().unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open(
                Source::Scenario {
                    scenario,
                    timetable: scenario.default_timetable,
                },
                window,
                cx,
            );
        });
    });
    frame(cx);
    assert_eq!(
        cx.read(|cx| shell.read(cx).app().read(cx).mode()),
        AppMode::Operate
    );
    assert!(has("go-home", cx));
    assert!(!has("set-home", cx));
}

#[gpui_kit::test]
fn save_image_button_appears_in_both_modes(cx: &mut TestAppContext) {
    let (_folder, shell, cx) = open(cx);
    assert!(has("save-image", cx));
    assert!(!disabled("save-image", cx));
    assert_eq!(label("save-image", cx), map_image::LABEL);
    assert_eq!(tooltip("save-image", cx), map_image::LABEL);

    let editing_labels: Vec<String> = ImageKind::ALL
        .into_iter()
        .filter(|&k| k != ImageKind::Operating)
        .map(|k| k.label().to_owned())
        .collect();
    assert_eq!(image_menu_labels(false), editing_labels);

    let scenario = SCENARIOS.first().unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open(
                Source::Scenario {
                    scenario,
                    timetable: scenario.default_timetable,
                },
                window,
                cx,
            );
        });
    });
    frame(cx);
    assert_eq!(
        cx.read(|cx| shell.read(cx).app().read(cx).mode()),
        AppMode::Operate
    );
    assert!(has("save-image", cx));
    assert!(!disabled("save-image", cx));
    assert_eq!(label("save-image", cx), map_image::LABEL);

    let operating_labels: Vec<String> = ImageKind::ALL
        .into_iter()
        .map(|k| k.label().to_owned())
        .collect();
    assert_eq!(image_menu_labels(true), operating_labels);
}
