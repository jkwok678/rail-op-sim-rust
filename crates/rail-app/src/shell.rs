//! The window: its toolbar, its shortcuts, opening a railway and the map.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{
    component::{ActiveTheme as _, alert::Alert, button::Button},
    prelude::*,
    *,
};

use crate::{
    art::ArtLibrary,
    fonts,
    map_view::MapView,
    railway::{self, Source},
    scene::MapScene,
};

actions!(
    rail,
    [OpenFile, FitToView, ZoomIn, ZoomOut, CloseWindow, Quit]
);

pub const APP_NAME: &str = "rail-op-sim";
const CONTEXT: &str = "Rail";

/// Call once, after `gpui_kit::init`.
pub fn init(cx: &mut App) -> Result<()> {
    fonts::register(cx)?;
    // why: the view keys are the web app's.
    let bindings: [(&str, Box<dyn Action>); 6] = [
        ("secondary-o", Box::new(OpenFile)),
        ("f", Box::new(FitToView)),
        ("=", Box::new(ZoomIn)),
        ("-", Box::new(ZoomOut)),
        ("secondary-w", Box::new(CloseWindow)),
        ("secondary-q", Box::new(Quit)),
    ];
    let context = Rc::new(KeyBindingContextPredicate::parse(CONTEXT)?);
    let mut loaded = Vec::new();
    for (keys, action) in bindings {
        // why: only `load` knows what `secondary` means on this system.
        let binding = KeyBinding::load(keys, action, Some(context.clone()), false, None, cx)?;
        loaded.push(binding);
    }
    cx.bind_keys(loaded);
    cx.on_action(|_: &Quit, cx| cx.quit());
    Ok(())
}

pub struct Shell {
    map: Entity<MapView>,
    art: Arc<ArtLibrary>,
    focus: FocusHandle,
    problem: Option<SharedString>,
    /// why: a newer open replaces the task, which drops the older one.
    loading: Task<()>,
    choosing: Task<()>,
}

impl Shell {
    pub fn new(
        scene: Arc<MapScene>,
        art: Arc<ArtLibrary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            map: cx.new(|_| MapView::new(scene, art.clone())),
            art,
            focus,
            problem: None,
            loading: Task::ready(()),
            choosing: Task::ready(()),
        }
    }

    pub fn map(&self) -> &Entity<MapView> {
        &self.map
    }

    /// Why the last file could not be opened.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Loads a railway off the main thread and shows it. If it cannot be
    /// loaded, what is on screen stays and the reason is shown.
    pub fn open(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        let art = self.art.clone();
        self.loading = cx.spawn_in(window, async move |this, cx| {
            let name = source.name();
            let loaded = cx
                .background_spawn(async move { railway::load(&source, &art) })
                .await;
            // why: this fails only once the window has gone, when there is nothing to show.
            let _ = this.update_in(cx, |this, window, cx| {
                match loaded {
                    Ok(scene) => {
                        window.set_window_title(&format!("{name} \u{2014} {APP_NAME}"));
                        this.problem = None;
                        this.map
                            .update(cx, |map, cx| map.set_scene(Arc::new(scene), cx));
                    }
                    Err(error) => this.problem = Some(format!("{name}: {error}").into()),
                }
                cx.notify();
            });
        });
    }

    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.choosing = cx.spawn_in(window, async move |this, cx| {
            // why: a cancelled dialog, or a closed one, changes nothing.
            let chosen = match paths.await {
                Ok(Ok(Some(paths))) => Ok(paths.into_iter().next()),
                Ok(Err(error)) => Err(error.to_string()),
                Ok(Ok(None)) | Err(_) => Ok(None),
            };
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(Some(path)) => this.open(Source::File(path), window, cx),
                Ok(None) => {}
                Err(error) => {
                    this.problem = Some(error.into());
                    cx.notify();
                }
            });
        });
    }

    fn on_map(&self, cx: &mut Context<Self>, act: fn(&mut MapView, &mut Context<MapView>)) {
        self.map.update(cx, act);
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problem = self.problem.clone().map(|problem| {
            div()
                .p_2()
                .child(
                    Alert::error("load-problem", problem.to_string()).on_close(cx.listener(
                        |this, _, window, cx| {
                            this.problem = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        },
                    )),
                )
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| this.choose_file(window, cx)))
            .on_action(cx.listener(|this, _: &FitToView, _, cx| {
                this.on_map(cx, MapView::fit_to_view);
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.on_map(cx, MapView::zoom_in)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.on_map(cx, MapView::zoom_out)))
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .p_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("open")
                            .label("Open\u{2026}")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_file(window, cx);
                            })),
                    )
                    .child(
                        Button::new("fit")
                            .label("Fit to view")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.on_map(cx, MapView::fit_to_view);
                            })),
                    ),
            )
            .children(problem)
            .child(div().flex_1().min_h_0().child(self.map.clone()))
    }
}
