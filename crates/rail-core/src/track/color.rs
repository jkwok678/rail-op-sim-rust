//! Default speeds and lengths, and how a track that differs from them is tinted.

use super::piece::Track;

/// why: km/h.
pub const DEFAULT_MAIN_SPEED: f64 = 200.0;
/// why: metres.
pub const DEFAULT_MAIN_LENGTH: f64 = 100.0;
/// why: km/h.
pub const DEFAULT_SECONDARY_SPEED: f64 = 200.0;
/// why: metres.
pub const DEFAULT_SECONDARY_LENGTH: f64 = 100.0;

pub const TRACK_COLOR_SPEED: u32 = 0xef4444;
pub const TRACK_COLOR_LENGTH: u32 = 0xeab308;
pub const TRACK_COLOR_BOTH: u32 = 0x3b82f6;
pub const TRACK_COLOR_ALPHA: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackColorState {
    Default,
    Speed,
    Length,
    Both,
}

/// why: a secondary path counts too, so `Speed` means some speed differs while every length matches.
pub fn track_color_state(track: &Track) -> TrackColorState {
    let secondary = track.kind().has_secondary_path();
    let speed_differs = track.main_speed != DEFAULT_MAIN_SPEED
        || (secondary && track.secondary_speed() != DEFAULT_SECONDARY_SPEED);
    let length_differs = track.main_length != DEFAULT_MAIN_LENGTH
        || (secondary && track.secondary_length() != DEFAULT_SECONDARY_LENGTH);

    match (speed_differs, length_differs) {
        (true, true) => TrackColorState::Both,
        (true, false) => TrackColorState::Speed,
        (false, true) => TrackColorState::Length,
        (false, false) => TrackColorState::Default,
    }
}
