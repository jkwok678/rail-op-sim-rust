//! What can be done with a selected area or a held piece.

use gpui_kit::*;

use crate::{map_view::MapView, shell::AppModel};

pub struct AreaPanel {}

impl AreaPanel {
    pub fn new(
        _app: Entity<AppModel>,
        _map: Entity<MapView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {}
    }
}

impl Render for AreaPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
