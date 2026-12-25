//! The speed, length, aspect and name of one element.

use gpui_kit::*;

use crate::{map_view::MapView, shell::AppModel};

pub struct ElementPanel {}

impl ElementPanel {
    pub fn new(
        _app: Entity<AppModel>,
        _map: Entity<MapView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {}
    }
}

impl Render for ElementPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
