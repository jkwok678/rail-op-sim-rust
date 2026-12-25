//! The files that are written: the railway, the timetable and what is exported from it.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{prelude::*, *};
use rail_core::{
    map::RailMap,
    timetable::{Timetable, describe_cell, timetable_spreadsheet, timetable_text_list},
};
use rail_editor::timetable::unusable_timetable_reason;
use rail_session::{
    documents::{DocumentFileFormat, encode_railway, encode_timetable},
    file_stamp::{FileTime, file_stamp},
    saves::AppMode,
    timetable_export::{TIMETABLE_CONTENTS, export_file_name},
};

use super::{Question, RailwayDocument, Shell, TimetableDocument, title};
use crate::settings::write_atomic;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimetableExport {
    TextList,
    Spreadsheet,
}

/// What goes into a document's file, taken when it was asked for.
enum Content {
    Railway(Arc<RailMap>),
    Timetable(Arc<Timetable>),
}

impl Content {
    fn stem(&self) -> &'static str {
        match self {
            Self::Railway(_) => "railway",
            Self::Timetable(_) => "timetable",
        }
    }

    fn encode(&self, format: DocumentFileFormat) -> Result<String, String> {
        match self {
            Self::Railway(map) => encode_railway(map, format),
            Self::Timetable(timetable) => encode_timetable(timetable, format),
        }
    }
}

/// Which document a written file may become the file of.
#[derive(Clone, Copy)]
enum Keep {
    /// A copy, which is nobody's file.
    Nothing,
    /// The railway, if it is still the one of this count.
    Railway(u64),
    /// The timetable, if it is still the one of this load.
    Timetable(u64),
}

/// A file's format by its name, or else the one the document had.
fn format_for(path: &Path, otherwise: DocumentFileFormat) -> DocumentFileFormat {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    match extension.as_deref() {
        Some("json") => DocumentFileFormat::Json,
        Some("yaml" | "yml") => DocumentFileFormat::Yaml,
        _ => otherwise,
    }
}

fn extension(format: DocumentFileFormat) -> &'static str {
    match format {
        DocumentFileFormat::Json => "json",
        DocumentFileFormat::Yaml => "yaml",
    }
}

/// Where a file dialog starts: beside `file`, or else with the player's documents.
pub(super) fn folder_of(file: Option<&Path>) -> PathBuf {
    file.and_then(Path::parent)
        .map(Path::to_path_buf)
        .or_else(dirs::document_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Shell {
    /// Writes the railway to its file, asking for one with `choose` or when it has none.
    pub(super) fn save_railway(
        &mut self,
        choose: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        if app.mode() != AppMode::Railway {
            return;
        }
        let document = app.document().clone();
        // why: taken now, so that what is opened while the file is picked is not written instead.
        let content = Content::Railway(Arc::clone(app.editor().read(cx).map()));
        let keep = Keep::Railway(self.opened);
        self.write_document(
            content,
            (document.path, document.format),
            choose,
            keep,
            window,
            cx,
        );
    }

    /// As [`Shell::save_railway`], for the timetable.
    pub(super) fn save_timetable(
        &mut self,
        choose: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        if app.mode() != AppMode::Timetable {
            return;
        }
        let document = app.timetable_document().clone();
        let timetable = app.timetable().read(cx);
        let content = Content::Timetable(Arc::clone(timetable.timetable()));
        let keep = Keep::Timetable(timetable.load_count());
        self.write_document(
            content,
            (document.path, document.format),
            choose,
            keep,
            window,
            cx,
        );
    }

    /// Keeps copies of the work that a question says will be lost.
    pub(super) fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Question::Replace { prompt, .. }) = &self.question else {
            return;
        };
        let railway = prompt
            .at_stake
            .loses("Railway")
            .then(|| Arc::clone(&prompt.at_stake.map));
        let timetable = prompt
            .at_stake
            .loses("Timetable")
            .then(|| Arc::clone(&prompt.at_stake.timetable));
        let app = self.app.read(cx);
        let formats = (app.document().format, app.timetable_document().format);
        if let Some(map) = railway {
            let to = (None, formats.0);
            self.write_document(Content::Railway(map), to, true, Keep::Nothing, window, cx);
        }
        if let Some(timetable) = timetable {
            let content = Content::Timetable(timetable);
            self.write_document(content, (None, formats.1), true, Keep::Nothing, window, cx);
        }
    }

    /// Writes `content` to the document's file, or to one asked for.
    fn write_document(
        &mut self,
        content: Content,
        (file, format): (Option<PathBuf>, DocumentFileFormat),
        choose: bool,
        keep: Keep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = file.clone().filter(|_| !choose);
        let folder = folder_of(file.as_deref());
        let name = file.as_deref().and_then(Path::file_name).map_or_else(
            || format!("{}.{}", content.stem(), extension(format)),
            |name| name.to_string_lossy().into_owned(),
        );
        let before = std::mem::replace(&mut self.writing, Task::ready(()));
        self.writing = cx.spawn_in(window, async move |this, cx| {
            // why: two writes of one file at once would spoil each other.
            before.await;
            let path = match held {
                Some(path) => Ok(Some(path)),
                None => {
                    let Ok(chosen) =
                        cx.update(|_, cx| cx.prompt_for_new_path(&folder, Some(&name)))
                    else {
                        return;
                    };
                    match chosen.await {
                        Ok(Ok(path)) => Ok(path),
                        Ok(Err(error)) => Err(error.to_string()),
                        Err(_) => Ok(None),
                    }
                }
            };
            let written = match path {
                Ok(None) => return,
                Err(error) => Err(error),
                Ok(Some(path)) => {
                    let format = format_for(&path, format);
                    cx.background_spawn(async move {
                        let text = content.encode(format)?;
                        write_atomic(&path, text.as_bytes()).map_err(|error| error.to_string())?;
                        Ok::<_, String>((path, format))
                    })
                    .await
                }
            };
            // why: this fails only once the window has gone.
            let _ = this.update_in(cx, |this, window, cx| {
                this.written(written, keep, window, cx);
            });
        });
    }

    fn written(
        &mut self,
        written: Result<(PathBuf, DocumentFileFormat), String>,
        keep: Keep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match written {
            Ok((path, format)) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(Question::Replace { prompt, .. }) = &mut self.question {
                    prompt.status = Some(format!(
                        "Saved {name}. Check you have the file before you continue."
                    ));
                }
                match keep {
                    Keep::Railway(opened) if opened == self.opened => {
                        window.set_window_title(&title(&name));
                        self.app.update(cx, |app, cx| {
                            app.document = RailwayDocument {
                                name,
                                format,
                                path: Some(path),
                            };
                            cx.notify();
                        });
                    }
                    Keep::Timetable(load)
                        if load == self.app.read(cx).timetable().read(cx).load_count() =>
                    {
                        self.app.update(cx, |app, cx| {
                            app.timetable_document = TimetableDocument {
                                format,
                                path: Some(path),
                            };
                            cx.notify();
                        });
                    }
                    Keep::Nothing | Keep::Railway(_) | Keep::Timetable(_) => {}
                }
                self.set_problem(None, cx);
            }
            Err(error) => {
                let message = format!("Nothing was saved. {error}");
                if let Some(Question::Replace { prompt, .. }) = &mut self.question {
                    prompt.status = Some(message.clone());
                }
                self.set_problem(Some(message.into()), cx);
            }
        }
        cx.notify();
    }

    /// Writes the timetable out as RailOS would, unless it has nothing fit to write.
    pub(super) fn export_timetable(
        &mut self,
        export: TimetableExport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.read(cx);
        let held = app.timetable().read(cx);
        let timetable = held.timetable();
        if unusable_timetable_reason(timetable, held.issues()).is_some() {
            return;
        }
        let map = Arc::clone(app.editor().read(cx).map());
        let place = |cell| describe_cell(&map, cell);
        let (text, extension) = match export {
            TimetableExport::TextList => (timetable_text_list(timetable, &place), "txt"),
            TimetableExport::Spreadsheet => (timetable_spreadsheet(timetable, &place), "csv"),
        };
        let name = export_file_name(
            timetable.title.as_deref(),
            extension,
            TIMETABLE_CONTENTS,
            &file_stamp(&FileTime::now()),
        );
        self.save_text(name, text, window, cx);
    }

    /// Asks where a file of text is to go, and writes it there.
    pub(super) fn save_text(
        &mut self,
        name: String,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = folder_of(self.app.read(cx).timetable_document().path.as_deref());
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let written = match chosen.await {
                Ok(Ok(Some(path))) => {
                    cx.background_spawn(async move {
                        write_atomic(&path, text.as_bytes()).map_err(|error| error.to_string())
                    })
                    .await
                }
                Ok(Err(error)) => Err(error.to_string()),
                Ok(Ok(None)) | Err(_) => Ok(()),
            };
            if let Err(error) = written {
                let message = format!("Nothing was saved. {error}");
                // why: this fails only once the window has gone.
                let _ = this.update(cx, |this, cx| this.set_problem(Some(message.into()), cx));
            }
        })
        .detach();
    }
}
