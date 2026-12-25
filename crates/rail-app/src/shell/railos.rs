//! RailOS import dialog and `.ttb` timetable export wired into the shell.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{prelude::*, *};
use rail_session::{
    documents::{DocumentFileFormat, check_operate, encode_railway, encode_timetable},
    saves::AppMode,
};

use super::{
    RailwayDocument, Shell, TimetableDocument,
    files::folder_of,
    flow::{Ask, NewTimetable, Opened, Railway},
};
use crate::{
    panels::railos_dialog::{RailosDialogActions, RailosDialogState, railos_dialog},
    railos_import::{
        ImportNotice, RailosImport, convert_railos_files, prepare_railos_export,
        railos_download_names, read_railos_source_files,
    },
    settings::write_atomic,
};

impl Shell {
    pub(super) fn open_railos_dialog(&mut self, cx: &mut Context<Self>) {
        let format = self.app.read(cx).settings().save_format;
        self.railos.open_with(format);
        cx.notify();
    }

    pub(super) fn close_railos_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.railos.close();
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn choose_railos_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        self.choosing = cx.spawn_in(window, async move |this, cx| {
            let chosen = match paths.await {
                Ok(Ok(Some(paths))) => Ok(paths),
                Ok(Err(error)) => Err(error.to_string()),
                Ok(Ok(None)) | Err(_) => Ok(Vec::new()),
            };
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(paths) if paths.is_empty() => {}
                Ok(paths) => this.load_railos_files_for_dialog(paths, window, cx),
                Err(error) => {
                    this.railos.set_error(error);
                    cx.notify();
                }
            });
        });
    }

    /// Reads and converts the given RailOS paths off the main thread into the import dialog.
    pub fn load_railos_files_for_dialog(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.railos_task = cx.spawn_in(window, async move |this, cx| {
            let converted = cx
                .background_spawn(async move {
                    let files = read_railos_source_files(&paths)?;
                    convert_railos_files(&files)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match converted {
                    Ok(result) => this.railos.set_result(result),
                    Err(message) => this.railos.set_error(message),
                }
                cx.notify();
            });
        });
    }

    fn save_railos_converted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let RailosDialogState::Converted { result, .. } = &self.railos.state else {
            return;
        };
        let result = result.clone();
        let format = self.railos.format;
        let names = railos_download_names(&result, format);
        let folder = folder_of(self.app.read(cx).document().path.as_deref());
        self.railos.set_save_problem(None);
        cx.notify();

        self.railos_task = cx.spawn_in(window, async move |this, cx| {
            let mut items: Vec<(String, RailosSaveContent)> = Vec::new();
            if let (Some(railway), Some(name)) = (result.railway, names.railway) {
                items.push((name, RailosSaveContent::Railway(railway.map)));
            }
            if let (Some(timetable), Some(name)) = (result.timetable, names.timetable) {
                items.push((name, RailosSaveContent::Timetable(timetable.timetable)));
            }
            let mut outcome: Result<(), String> = Ok(());
            for (name, content) in items {
                let Ok(chosen) = cx.update(|_, cx| cx.prompt_for_new_path(&folder, Some(&name)))
                else {
                    return;
                };
                let path = match chosen.await {
                    Ok(Ok(Some(path))) => path,
                    Ok(Ok(None)) | Err(_) => continue,
                    Ok(Err(error)) => {
                        outcome = Err(error.to_string());
                        break;
                    }
                };
                let written = cx
                    .background_spawn(async move {
                        let text = match content {
                            RailosSaveContent::Railway(map) => encode_railway(&map, format)?,
                            RailosSaveContent::Timetable(timetable) => {
                                encode_timetable(&timetable, format)?
                            }
                        };
                        write_atomic(&path, text.as_bytes()).map_err(|error| error.to_string())
                    })
                    .await;
                if let Err(error) = written {
                    outcome = Err(format!("Nothing was saved. {error}"));
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.railos.set_save_problem(outcome.err());
                cx.notify();
            });
        });
    }

    fn open_railos_converted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let RailosDialogState::Converted { result, .. } = &self.railos.state else {
            return;
        };
        let result = result.clone();
        let format = self.railos.format;
        self.open_railos_import(result, format, window, cx);
    }

    fn open_railos_import(
        &mut self,
        result: RailosImport,
        format: DocumentFileFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut names = Vec::new();
        if let Some(railway) = &result.railway {
            names.push(railway.name.clone());
        }
        if let Some(timetable) = &result.timetable {
            names.push(timetable.name.clone());
        }
        let import_notice = ImportNotice::from_import(&result);
        let app = self.app.read(cx);
        let held_map = Arc::clone(app.editor().read(cx).map());
        let held_timetable = Arc::clone(app.timetable().read(cx).timetable());
        let map = result
            .railway
            .as_ref()
            .map_or(&held_map, |railway| &railway.map);
        let timetable = result
            .timetable
            .as_ref()
            .map_or(&held_timetable, |timetable| &timetable.timetable);
        let mode = if result.railway.is_some() && result.timetable.is_some() {
            if check_operate(map, timetable).is_ok() {
                AppMode::Operate
            } else {
                AppMode::Railway
            }
        } else if result.railway.is_some() {
            AppMode::Railway
        } else {
            AppMode::Timetable
        };
        let opened = Opened {
            ask: Ask::Replace {
                title: format!("Open {}?", names.join(" and ")),
                confirm: "Replace and open",
            },
            session_lost: false,
            railway: result.railway.map(|railway| Railway {
                map: railway.map,
                document: RailwayDocument {
                    name: railway.name,
                    format,
                    // why: saving should write a .json/.yaml copy rather than overwrite the .rly.
                    path: None,
                },
            }),
            timetable: result.timetable.map(|timetable| NewTimetable {
                timetable: timetable.timetable,
                document: TimetableDocument { format, path: None },
            }),
            mode,
            snapshot: None,
            from_files: true,
            import_notice,
            start_tutorial: None,
        };
        self.railos.close();
        self.show(opened, window, cx);
    }

    pub(super) fn export_railos_timetable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        let timetable = Arc::clone(app.timetable().read(cx).timetable());
        let export = prepare_railos_export(&timetable);
        let folder = folder_of(app.timetable_document().path.as_deref());
        let suggested = export.file_name.clone();
        let chosen = cx.prompt_for_new_path(&folder, Some(&suggested));
        self.railos_task = cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => path,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    let message = format!("Nothing was saved. {error}");
                    let _ = this.update(cx, |this, cx| {
                        this.set_problem(Some(message.into()), cx);
                    });
                    return;
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.write_railos_export_bytes(path, export.bytes, export.warnings, window, cx);
            });
        });
    }

    /// Exports the open timetable as a RailOS `.ttb` file directly to `path`.
    pub fn write_railos_export_to(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let timetable = Arc::clone(self.app.read(cx).timetable().read(cx).timetable());
        let export = prepare_railos_export(&timetable);
        self.write_railos_export_bytes(path, export.bytes, export.warnings, window, cx);
    }

    fn write_railos_export_bytes(
        &mut self,
        path: PathBuf,
        bytes: Vec<u8>,
        warnings: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.railos_task = cx.spawn_in(window, async move |this, cx| {
            let written = cx
                .background_spawn(async move {
                    write_atomic(&path, &bytes).map_err(|error| error.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| match written {
                Ok(()) => {
                    this.import_notice = ImportNotice::from_export(file_name, warnings);
                    this.set_problem(None, cx);
                    cx.notify();
                }
                Err(error) => {
                    let message = format!("Nothing was saved. {error}");
                    this.set_problem(Some(message.into()), cx);
                }
            });
        });
    }

    pub(super) fn render_railos_dialog(&self, cx: &mut Context<Self>) -> AnyElement {
        let on_format = cx.listener(|this, format: &DocumentFileFormat, _, cx| {
            this.railos.set_format(*format);
            cx.notify();
        });
        let actions = RailosDialogActions {
            on_close: Box::new(cx.listener(|this, _, window, cx| {
                this.close_railos_dialog(window, cx);
            })),
            on_choose: Box::new(cx.listener(|this, _, window, cx| {
                this.choose_railos_files(window, cx);
            })),
            on_format_change: Box::new(move |format, window, cx| {
                on_format(&format, window, cx);
            }),
            on_toggle_warnings: Box::new(cx.listener(|this, _, _, cx| {
                this.railos.toggle_warnings();
                cx.notify();
            })),
            on_save: Box::new(cx.listener(|this, _, window, cx| {
                this.save_railos_converted(window, cx);
            })),
            on_open_in_editor: Box::new(cx.listener(|this, _, window, cx| {
                this.open_railos_converted(window, cx);
            })),
        };
        railos_dialog(&self.railos, actions, cx)
    }
}

enum RailosSaveContent {
    Railway(Arc<rail_core::map::RailMap>),
    Timetable(Arc<rail_core::timetable::Timetable>),
}
