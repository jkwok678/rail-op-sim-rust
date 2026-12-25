//! Track pieces: what each one is, which links it has and which way trains may run.

mod color;
mod data;
mod kind;
mod labels;
mod links;
mod piece;
mod platform_slots;
mod signal_aspects;
mod turns;

pub use color::{
    DEFAULT_MAIN_LENGTH, DEFAULT_MAIN_SPEED, DEFAULT_SECONDARY_LENGTH, DEFAULT_SECONDARY_SPEED,
    TRACK_COLOR_ALPHA, TRACK_COLOR_BOTH, TRACK_COLOR_LENGTH, TRACK_COLOR_SPEED, TrackColorState,
    track_color_state,
};
pub use data::{TrackData, TrackDataOptions};
pub use kind::{KindMeta, Subtype, TrackDataError, TrackKind};
pub use labels::{aspect_to_label, subtype_with_aspect};
pub use links::{DirectedFlow, LINK_CENTRE, Rail, is_traversable_link_pair, opposite_link};
pub use piece::{PreferredDirection, Track, TrackDirectionality};
pub use platform_slots::PlatformSlots;
pub use signal_aspects::SignalAspect;
pub use turns::{Turn, TurnedTrack, turn_link, turn_parapet, turn_track};

#[cfg(test)]
mod tests;
