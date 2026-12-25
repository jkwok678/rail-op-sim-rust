//! The desktop app.

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use gpui_kit::{prelude::*, *};
use rail_app::{art::ArtLibrary, fps, railway::Source, shell};

fn main() -> ExitCode {
    let mut source = Source::Bundled;
    let mut timed = false;
    for argument in std::env::args_os().skip(1) {
        if argument == "--fps" {
            timed = true;
        } else {
            source = Source::File(PathBuf::from(argument));
        }
    }
    let art = match ArtLibrary::load() {
        Ok(art) => Arc::new(art),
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
                    title: Some(shell::APP_NAME.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut shell = shell::Shell::new(Arc::default(), art, window, cx);
                    shell.open(source, window, cx);
                    if timed {
                        fps::run(shell.map().clone(), window, cx);
                    }
                    shell
                })
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
    ExitCode::SUCCESS
}
