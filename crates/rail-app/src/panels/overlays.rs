//! What lies over the map while a session is open.

use gpui_kit::{prelude::*, *};
use rail_session::session::Session;

use crate::{map_view::MapView, shell::AppModel};

/// The warning lines, in the column at the top centre of the map.
pub struct Column;

impl Column {
    pub fn new(
        _session: Entity<Session>,
        _map: Entity<MapView>,
        _app: Entity<AppModel>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self
    }
}

impl Render for Column {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Lights and tooltips, in a layer as large as the map. Its parent takes no
/// clicks, so only what is drawn here should occlude the map.
pub struct Layer;

impl Layer {
    pub fn new(
        _session: Entity<Session>,
        _map: Entity<MapView>,
        _app: Entity<AppModel>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self
    }
}

impl Render for Layer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
