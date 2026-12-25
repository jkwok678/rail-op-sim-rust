//! What railway mode shows around and over the map.

use gpui_kit::*;

use crate::{map_view::MapView, shell::AppModel};

pub struct Builder {}

impl Builder {
    pub fn new(
        _app: Entity<AppModel>,
        _map: Entity<MapView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {}
    }
}

impl Render for Builder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
