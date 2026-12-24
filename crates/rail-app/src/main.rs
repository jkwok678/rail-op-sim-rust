//! The desktop app.

use std::{process::ExitCode, sync::Arc};

use gpui_kit::{prelude::*, *};
use rail_app::{art::ArtLibrary, demo, shell};

fn main() -> ExitCode {
    let loaded = ArtLibrary::load().and_then(|art| Ok((demo::scene(&art)?, art)));
    let (scene, art) = match loaded {
        Ok((scene, art)) => (Arc::new(scene), Arc::new(art)),
        Err(error) => {
            eprintln!("rail-app: {error}");
            return ExitCode::FAILURE;
        }
    };
    application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            if let Err(error) = shell::init(cx) {
                eprintln!("rail-app: {error}");
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(800.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("rail-op-sim".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| shell::Shell::new(scene, art, window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    ExitCode::SUCCESS
}
