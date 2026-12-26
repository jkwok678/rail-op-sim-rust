//! Reading what the player opens, off the main thread.

use std::{path::PathBuf, sync::Arc};

use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::{prelude::*, *};
use rail_session::{
    documents::{check_operate, open_timetable},
    saves::AppMode,
};
use url::Url;

use super::{
    RailwayDocument, Shell, TimetableDocument,
    flow::{Ask, FailureAt, NewTimetable, Opened, Railway, asks},
};
use crate::{
    railos_import::{ImportNotice, is_railos_path},
    railway::{self, OpenError, Source},
};

fn paths_of(urls: &[String]) -> Vec<PathBuf> {
    urls.iter()
        .filter_map(|url| Url::parse(url).ok())
        .filter(|url| url.scheme() == "file")
        .filter_map(|url| url.to_file_path().ok())
        .collect()
}

impl Shell {
    /// Loads off the main thread and shows what was opened, ready to operate if
    /// it can be. If it cannot be loaded, what is open stays and the reason is shown.
    pub fn open(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        self.open_source(source, None, window, cx);
    }

    /// Opens the files the system sends, as when one is double-clicked in Finder.
    pub fn open_sent(
        mut sent: mpsc::UnboundedReceiver<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            while let Some(urls) = sent.next().await {
                let mut paths = paths_of(&urls);
                let source = match paths.len() {
                    0 => continue,
                    1 => paths.pop().map(Source::File),
                    _ => Some(Source::Files(paths)),
                };
                let opened = this.update_in(cx, |this, window, cx| {
                    if let Some(source) = source {
                        this.railos.close();
                        this.open(source, window, cx);
                    }
                });
                if opened.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Opens what was picked in the file dialog, which leaves the mode as it is.
    pub(super) fn open_picked(
        &mut self,
        mut paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.app.read(cx).mode() == AppMode::Timetable {
            if let Some(path) = paths.pop() {
                self.open_timetable_file(path, window, cx);
            }
            return;
        }
        let names: Vec<_> = paths
            .iter()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy())
            .collect();
        let ask = Ask::Replace {
            title: format!("Open {}?", names.join(" and ")),
            confirm: "Replace and open",
        };
        let source = match paths.len() {
            1 => paths.pop().map(Source::File),
            _ => Some(Source::Files(paths)),
        };
        if let Some(source) = source {
            self.open_source(source, Some(ask), window, cx);
        }
    }

    pub(super) fn open_timetable_file(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load(FailureAt::Timetable, window, cx, move || {
            if is_railos_path(&path) {
                let loaded = railway::load(&Source::File(path))?;
                let import_notice = (!loaded.warnings.is_empty()).then_some(ImportNotice {
                    file_names: loaded.imported_names,
                    warnings: loaded.warnings,
                    exported: false,
                    expanded: false,
                });
                let timetable = loaded
                    .timetable
                    .ok_or_else(|| OpenError::Railos("Pick a .ttb timetable file.".to_owned()))?;
                return Ok(Opened {
                    ask: Ask::Replace {
                        title: "Open this timetable?".to_owned(),
                        confirm: "Replace timetable",
                    },
                    session_lost: false,
                    railway: None,
                    timetable: Some(NewTimetable {
                        timetable: timetable.timetable,
                        document: TimetableDocument {
                            format: timetable.format,
                            path: None,
                        },
                    }),
                    mode: AppMode::Timetable,
                    snapshot: None,
                    from_files: true,
                    import_notice,
                    start_tutorial: None,
                });
            }
            let file = open_timetable(&path)?;
            Ok(Opened {
                ask: Ask::Replace {
                    title: "Open this timetable?".to_owned(),
                    confirm: "Replace timetable",
                },
                session_lost: false,
                railway: None,
                timetable: Some(NewTimetable {
                    timetable: file.timetable,
                    document: TimetableDocument {
                        format: file.format,
                        path: Some(path),
                    },
                }),
                mode: AppMode::Timetable,
                snapshot: None,
                from_files: true,
                import_notice: None,
                start_tutorial: None,
            })
        });
    }

    /// Opens a railway and starts an empty timetable on it.
    pub(super) fn new_timetable_on(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load(FailureAt::Window, window, cx, move || {
            let loaded = railway::load(&Source::Files(paths))?;
            let import_notice = (!loaded.warnings.is_empty()).then_some(ImportNotice {
                file_names: loaded.imported_names,
                warnings: loaded.warnings,
                exported: false,
                expanded: false,
            });
            let railway = loaded.railway.ok_or_else(|| {
                OpenError::Railos("Pick a railway file (.json, .yaml, or .rly).".to_owned())
            })?;
            Ok(Opened {
                ask: asks(&railway.file.name, false),
                session_lost: false,
                timetable: Some(NewTimetable::empty(railway.file.format)),
                railway: Some(Railway {
                    map: railway.file.map,
                    document: RailwayDocument {
                        name: railway.file.name,
                        format: railway.file.format,
                        path: railway.path,
                    },
                }),
                mode: AppMode::Timetable,
                snapshot: None,
                from_files: false,
                import_notice,
                start_tutorial: None,
            })
        });
    }

    /// With `picked` the player stays in the mode they are in.
    pub(super) fn open_source(
        &mut self,
        source: Source,
        picked: Option<Ask>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        let held_map = Arc::clone(app.editor().read(cx).map());
        let held_timetable = Arc::clone(app.timetable().read(cx).timetable());
        let mode = app.mode();
        self.load(FailureAt::Window, window, cx, move || {
            let loaded = railway::load(&source)?;
            let map = loaded
                .railway
                .as_ref()
                .map_or(&held_map, |railway| &railway.file.map);
            let timetable = loaded
                .timetable
                .as_ref()
                .map_or(&held_timetable, |file| &file.timetable);
            let name = loaded.railway.as_ref().map(|railway| &railway.file.name);
            // why: a railway opened by itself is there to be worked on.
            let wanted = if loaded.timetable.is_some() {
                AppMode::Operate
            } else {
                AppMode::Railway
            };
            let operate = loaded.timetable.is_some()
                && (name.is_some() || matches!(source, Source::Scenario { .. }))
                && check_operate(map, timetable).is_ok();
            let name = name
                .or(loaded.timetable.as_ref().map(|file| &file.name))
                .map_or("", String::as_str);
            let (ask, mode) = match picked {
                Some(ask) => (ask, mode),
                None => (asks(name, operate), wanted),
            };
            // why: a scenario's timetable has no file of the player's to save to.
            let timetable_path = loaded.timetable.as_ref().and_then(|file| match &source {
                Source::File(path) if !is_railos_path(path) => Some(path.clone()),
                Source::Files(paths) => paths
                    .iter()
                    .rev()
                    .find(|path| {
                        !is_railos_path(path)
                            && path
                                .file_name()
                                .is_some_and(|name| name.to_string_lossy() == file.name.as_str())
                    })
                    .cloned(),
                Source::File(_) | Source::Bundled | Source::Scenario { .. } => None,
            });
            let import_notice = (!loaded.warnings.is_empty()).then_some(ImportNotice {
                file_names: loaded.imported_names,
                warnings: loaded.warnings,
                exported: false,
                expanded: false,
            });
            Ok(Opened {
                ask,
                session_lost: false,
                mode,
                snapshot: None,
                from_files: true,
                import_notice,
                start_tutorial: None,
                timetable: loaded.timetable.map(|file| NewTimetable {
                    timetable: file.timetable,
                    document: TimetableDocument {
                        format: file.format,
                        path: timetable_path,
                    },
                }),
                railway: loaded.railway.map(|railway| Railway {
                    map: railway.file.map,
                    document: RailwayDocument {
                        name: railway.file.name,
                        format: railway.file.format,
                        path: railway.path,
                    },
                }),
            })
        });
    }

    pub(super) fn load(
        &mut self,
        failure_at: FailureAt,
        window: &mut Window,
        cx: &mut Context<Self>,
        load: impl FnOnce() -> Result<Opened, OpenError> + Send + 'static,
    ) {
        self.loading = cx.spawn_in(window, async move |this, cx| {
            let loaded = cx.background_spawn(async move { load() }).await;
            // why: this fails only once the window has gone, when there is nothing to show.
            let _ = this.update_in(cx, |this, window, cx| match loaded {
                Ok(opened) => this.show(opened, window, cx),
                Err(error) => match failure_at {
                    FailureAt::Window => this.set_problem(Some(error.to_string().into()), cx),
                    FailureAt::Timetable => this.edit_timetable(cx, |timetable, _| {
                        timetable.set_load_error(Some(error.to_string()));
                    }),
                },
            });
        });
    }
}
