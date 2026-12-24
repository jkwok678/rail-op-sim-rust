//! What kinds and aspects are called.

// why: `label` gives serializer names ("StraightTrack"); the UI must not show those.

use super::kind::TrackKind;
use super::signal_aspects::SignalAspect;

impl TrackKind {
    /// The serializer's name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Straight => "StraightTrack",
            Self::Directed => "DirectedTrack",
            Self::Curved => "CurvedTrack",
            Self::Linked => "LinkedTrack",
            Self::Exit => "ExitTrack",
            Self::Buffer => "BufferTrack",
            Self::Signal => "SignalTrack",
            Self::BridgeUnderpass => "BridgeUnderpassTrack",
            Self::Switch => "SwitchTrack",
            Self::Crossover => "CrossoverTrack",
            Self::Flyover => "FlyoverTrack",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Straight => "Straight",
            Self::Directed => "Directed",
            Self::Curved => "Curved",
            Self::Linked => "Linked",
            Self::Exit => "Exit",
            Self::Buffer => "Buffer",
            Self::Signal => "Signal",
            Self::BridgeUnderpass => "Bridge / Underpass",
            Self::Switch => "Switch",
            Self::Crossover => "Crossover",
            Self::Flyover => "Flyover",
        }
    }

    pub fn phrase(self) -> &'static str {
        match self {
            Self::Straight => "straight track",
            Self::Directed => "directed track",
            Self::Curved => "curved track",
            Self::Linked => "linked track",
            Self::Exit => "exit track",
            Self::Buffer => "buffer",
            Self::Signal => "signal",
            Self::BridgeUnderpass => "bridge / underpass",
            Self::Switch => "switch",
            Self::Crossover => "crossover",
            Self::Flyover => "flyover",
        }
    }
}

/// why: a hand-edited save can store an aspect outside the enum, and that still has to render.
pub fn aspect_to_label(aspect: i32) -> String {
    match SignalAspect::from_value(aspect) {
        Some(SignalAspect::FourAspect) => "4-aspect".to_owned(),
        Some(SignalAspect::ThreeAspect) => "3-aspect".to_owned(),
        Some(SignalAspect::TwoAspect) => "2-aspect".to_owned(),
        Some(SignalAspect::Shunt) => "Shunt".to_owned(),
        None => format!("{aspect}-aspect"),
    }
}

pub fn subtype_with_aspect(subtype: &str, aspect: Option<i32>) -> String {
    match aspect {
        Some(aspect) => format!("{subtype} ({})", aspect_to_label(aspect)),
        None => subtype.to_owned(),
    }
}
