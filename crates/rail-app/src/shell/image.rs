//! Saving a picture of the whole railway.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{AppContext as _, Context, Window};
use rail_session::{file_stamp::FileTime, saves::AppMode};

use super::Shell;
use crate::{
    map_image::{self, Content, ImageKind, Request},
    settings::write_atomic,
};

const FAILED: &str = "Nothing was saved.";

impl Shell {
    fn image_request(&self, kind: ImageKind, cx: &Context<Self>) -> Result<Request, &'static str> {
        let app = self.app.read(cx);
        let content = match kind {
            ImageKind::Plain => Content::Plain,
            ImageKind::Grid => Content::Grid,
            ImageKind::Directions => Content::Directions,
            ImageKind::Operating => Content::Operating {
                view: app
                    .session()
                    .and_then(|session| session.read(cx).view.clone())
                    .ok_or("The simulation is not running.")?,
                // why: the setting alone, as an image is never zoomed out.
                long_refs: app.settings().show_long_service_refs,
            },
        };
        Ok(Request {
            map: Arc::clone(app.editor().read(cx).map()),
            content,
            signals_on_right: app.settings().signals_on_right,
        })
    }

    /// Makes a picture of the railway as it now is, asks where it is to go and
    /// writes it there. One is made at a time.
    pub(super) fn save_image(
        &mut self,
        kind: ImageKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.imaging.is_some() {
            return;
        }
        let request = match self.image_request(kind, cx) {
            Ok(request) => request,
            Err(problem) => {
                self.set_problem(Some(format!("{FAILED} {problem}").into()), cx);
                return;
            }
        };
        let app = self.app.read(cx);
        // why: an image goes beside its railway, if that has a file.
        let folder = (app.mode() != AppMode::Operate)
            .then(|| app.document().path.as_deref()?.parent().map(PathBuf::from))
            .flatten()
            .or_else(dirs::document_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let name = map_image::file_name(&FileTime::now());
        let art = Arc::clone(&self.art);
        let composed = cx.background_spawn(async move { map_image::compose(&art, &request) });
        self.imaging = Some(cx.spawn_in(window, async move |this, cx| {
            let saved: Result<bool, String> = async {
                // why: a railway that cannot be drawn is said before a file is asked for.
                let composed = composed.await.map_err(|error| error.to_string())?;
                let Ok(chosen) = cx.update(|_, cx| cx.prompt_for_new_path(&folder, Some(&name)))
                else {
                    return Ok(false);
                };
                let path = match chosen.await {
                    Ok(Ok(Some(path))) => path,
                    Ok(Err(error)) => return Err(error.to_string()),
                    Ok(Ok(None)) | Err(_) => return Ok(false),
                };
                cx.background_spawn(async move {
                    let png = composed.png().map_err(|error| error.to_string())?;
                    write_atomic(&path, &png).map_err(|error| error.to_string())
                })
                .await?;
                Ok(true)
            }
            .await;
            // why: this fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                this.imaging = None;
                match saved {
                    // why: a save that worked clears only a save's own message.
                    Ok(true) => {
                        if this.problem(cx).is_some_and(|p| p.starts_with(FAILED)) {
                            this.set_problem(None, cx);
                        }
                    }
                    Ok(false) => {}
                    Err(error) => {
                        this.set_problem(Some(format!("{FAILED} {error}").into()), cx);
                    }
                }
                cx.notify();
            });
        }));
    }
}
