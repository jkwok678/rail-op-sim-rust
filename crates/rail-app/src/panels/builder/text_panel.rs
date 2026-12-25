//! What the text tool adds, and the steps it keeps to.

use gpui_kit::*;

use crate::{map_view::MapView, shell::AppModel};

pub struct TextPanel {}

impl TextPanel {
    pub fn new(
        _app: Entity<AppModel>,
        _map: Entity<MapView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {}
    }
}

impl Render for TextPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
