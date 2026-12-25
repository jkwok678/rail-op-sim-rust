//! The side panel's contents while a session is open.

use gpui_kit::{prelude::*, *};
use rail_session::session::Session;

use crate::{map_view::MapView, shell::AppModel};

pub struct OperatePanel;

impl OperatePanel {
    /// Made anew for each session, and fills the side panel.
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

impl Render for OperatePanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
