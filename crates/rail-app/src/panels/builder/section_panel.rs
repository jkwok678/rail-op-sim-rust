//! The speed and length of a stretch of track, and the heatmaps.

use gpui_kit::*;

use crate::{map_view::MapView, shell::AppModel};

pub struct SectionPanel {}

impl SectionPanel {
    pub fn new(
        _app: Entity<AppModel>,
        _map: Entity<MapView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {}
    }
}

impl Render for SectionPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
