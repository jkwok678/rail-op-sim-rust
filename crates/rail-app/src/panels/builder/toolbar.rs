//! The tools, undo and the overlays, in a bar that can be moved.

use gpui_kit::*;

use crate::{map_view::MapView, shell::AppModel};

pub struct Toolbar {}

impl Toolbar {
    pub fn new(
        _app: Entity<AppModel>,
        _map: Entity<MapView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {}
    }
}

impl Render for Toolbar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
