//! The desktop app.

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use futures::channel::mpsc;
use gpui_kit::{prelude::*, *};
use rail_app::{art::ArtLibrary, fps, platform, railway::Source, shell, sound, theme};
use rail_session::saves::default_folder;

fn main() -> ExitCode {
    let mut files = Vec::new();
    let mut timed = false;
    let mut data = None;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--fps" {
            timed = true;
        } else if argument == "--data" {
            let Some(folder) = arguments.next() else {
                eprintln!("rail-app: --data needs a folder");
                return ExitCode::FAILURE;
            };
            data = Some(PathBuf::from(folder));
        } else {
            files.push(PathBuf::from(argument));
        }
    }
    let source = match files.len() {
        0 => timed.then_some(Source::Bundled),
        1 => files.pop().map(Source::File),
        _ => Some(Source::Files(files)),
    };
    // why: a timing run must leave the player's last session alone.
    let saves = data.or_else(|| default_folder().filter(|_| !timed));
    let art = match ArtLibrary::load() {
        Ok(art) => Arc::new(art),
        Err(error) => {
            eprintln!("rail-app: {error}");
            return ExitCode::FAILURE;
        }
    };
    // why: a file opened from Finder can arrive before there is a window to show it in.
    let (send, sent) = mpsc::unbounded();
    let app = application().with_assets(assets::AllAssets);
    app.on_open_urls(move |urls| {
        let _ = send.unbounded_send(urls);
    });
    app.run(move |cx: &mut App| {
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
                let app = shell.app().clone();
                app.update(cx, |app, cx| {
                    app.sound = sound::system_sound();
                    if let Some(path) = platform::settings_file() {
                        app.remember_settings(path, cx);
                    }
                });
                theme::apply(app.read(cx).settings().theme, Some(window), cx);
                if let Some(folder) = saves {
                    shell.keep_saves_in(folder, window, cx);
                }
                match source {
                    Some(source) => shell.open(source, window, cx),
                    None => app.update(cx, |app, cx| app.set_home_open(true, cx)),
                }
                shell::Shell::open_sent(sent, window, cx);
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
