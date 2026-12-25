//! The words of the dialogs that stop the clock.

use rail_sim::types::RunState;
use rail_sim::view_types::SimView;

pub const MESSAGE_OK: &str = "OK";
pub const LOCK_TITLE: &str = "Lock this route?";
pub const LOCK_DESCRIPTION: &str = "A moving train is on this route or coming towards it, so the clock has stopped while you decide. If you lock the route, its signals go to danger at once and it counts as a SPAD risk: the train may not stop in time and could pass one. The track stays locked for two minutes.";
pub const KEEP_ROUTE: &str = "Keep route";
pub const LOCK_ROUTE: &str = "Lock route";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageDialog {
    pub id: i64,
    pub title: &'static str,
    pub text: String,
}

/// why: the engine has already stopped the clock, and carries on by itself once this is closed.
pub fn message_dialog(view: Option<&SimView>) -> Option<MessageDialog> {
    let view = view?;
    let message = view.message.as_ref()?;
    Some(MessageDialog {
        id: message.id,
        title: if view.run == RunState::Prestart {
            "Message"
        } else {
            "The clock has stopped"
        },
        text: message.text.clone(),
    })
}

#[cfg(test)]
mod tests;
