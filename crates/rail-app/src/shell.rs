//! The window: its toolbar, its shortcuts and the map.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{
    component::{ActiveTheme as _, button::Button},
    prelude::*,
    *,
};

use crate::{art::ArtLibrary, fonts, map_view::MapView, scene::MapScene};

actions!(rail, [FitToView, ZoomIn, ZoomOut, CloseWindow, Quit]);

const CONTEXT: &str = "Rail";

/// Call once, after `gpui_kit::init`.
pub fn init(cx: &mut App) -> Result<()> {
    fonts::register(cx)?;
    // why: the view keys are the web app's.
    let bindings: [(&str, Box<dyn Action>); 5] = [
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
    focus: FocusHandle,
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
            map: cx.new(|_| MapView::new(scene, art)),
            focus,
        }
    }

    pub fn map(&self) -> &Entity<MapView> {
        &self.map
    }

    fn on_map(&self, cx: &mut Context<Self>, act: fn(&mut MapView, &mut Context<MapView>)) {
        self.map.update(cx, act);
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .key_context(CONTEXT)
            .track_focus(&self.focus)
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
                    .p_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("fit")
                            .label("Fit to view")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.on_map(cx, MapView::fit_to_view);
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().child(self.map.clone()))
    }
}
