//! Message boxes, which stop the clock until the player closes them.

use crate::log::PerformanceLog;
use crate::types::{CommandResult, LogLevel, SimMessage, SimState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub level: LogLevel,
    pub text: String,
    /// why: RailOS shortens some lines on screen, such as a delay without its reason. `None` shows `text`.
    pub screen: Option<String>,
    /// why: the message box often words the same thing differently. `None` shows `text`.
    pub message: Option<String>,
}

/// why: RailOS stops the clock while a message box is open, so the engine takes no steps until each one is closed.
pub fn is_held(state: &SimState) -> bool {
    !state.messages.is_empty()
}

/// why: one event is told in three places, and doing it here keeps them from drifting apart.
pub fn announce(state: &mut SimState, log: &mut PerformanceLog, announcement: Announcement) {
    let Announcement {
        level,
        text,
        screen,
        message,
    } = announcement;
    let screen = screen.unwrap_or_else(|| text.clone());
    log.shown(state.time, level, text.as_str(), screen);
    state.messages.push(SimMessage {
        id: state.next_message_id,
        text: message.unwrap_or(text),
    });
    state.next_message_id += 1;
}

/// why: named by id, so a double click cannot close the next message unread.
pub fn acknowledge(state: &mut SimState, id: i64) -> CommandResult {
    match state.messages.iter().position(|m| m.id == id) {
        Some(at) => {
            state.messages.remove(at);
            CommandResult::done()
        }
        None => CommandResult::refused("That message is already closed."),
    }
}

#[cfg(test)]
mod tests;
