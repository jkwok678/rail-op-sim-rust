//! Asking for the words of a label or the name of an element.

use gpui_kit::*;

use crate::{map_view::MapView, shell::AppModel};

pub struct LabelDialogs {}

impl LabelDialogs {
    pub fn new(
        _app: Entity<AppModel>,
        _map: Entity<MapView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {}
    }
}

impl Render for LabelDialogs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
