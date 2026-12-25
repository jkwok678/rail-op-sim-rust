//! The welcome screen and the saves dialog, which need no session.

use gpui_kit::{prelude::*, *};

use crate::{map_view::MapView, shell::AppModel};

pub struct Welcome;

impl Welcome {
    /// Made once, and drawn over the whole window. What it shows follows
    /// [`AppModel::home_open`] and [`AppModel::saves_open`], and the session, if
    /// there is one, is [`AppModel::session`].
    pub fn new(
        _map: Entity<MapView>,
        _app: Entity<AppModel>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self
    }
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
