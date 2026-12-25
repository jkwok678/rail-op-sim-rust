//! The train menu and the dialogs of a session.

use gpui_kit::{prelude::*, *};
use rail_session::session::Session;

use crate::{map_view::MapView, shell::AppModel};

pub struct Dialogs;

impl Dialogs {
    /// Made anew for each session, and drawn last over the whole window: give
    /// whatever it shows an absolute position.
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

impl Render for Dialogs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
