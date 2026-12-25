//! The lights over the map that say a train needs the signaller.

use rail_sim::types::{RunState, TrainStatus, WaitReason};
use rail_sim::view_types::{SimView, TrainView};

/// why: RailOS `InterfaceUnit.cpp` order, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttentionLight {
    Crash,
    Derail,
    Spad,
    Failed,
    CallOn,
    SignalStop,
    Buffers,
    Crossing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightColour {
    Red,
    Yellow,
    Orange,
    Fuchsia,
    Green,
    Cyan,
    Amber,
}

impl AttentionLight {
    pub const ALL: [Self; 8] = [
        Self::Crash,
        Self::Derail,
        Self::Spad,
        Self::Failed,
        Self::CallOn,
        Self::SignalStop,
        Self::Buffers,
        Self::Crossing,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Crash => "Train crashed",
            Self::Derail => "Train derailed",
            Self::Spad => "Signal passed at danger",
            Self::Failed => "Train failed",
            Self::CallOn => "Train waiting to be called on",
            Self::SignalStop => "Train stopped at a signal",
            Self::Buffers => "Train stopped at buffers",
            Self::Crossing => "Level crossing left down",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Crash => "A train has crashed.",
            Self::Derail => "A train has derailed.",
            Self::Spad => "A train has passed a signal at danger.",
            Self::Failed => {
                "A train has failed. Once it has stopped, take signaller control and repair it."
            }
            Self::CallOn => "A train is waiting at a signal and can be called on.",
            Self::SignalStop => "A train is stopped at a red signal.",
            Self::Buffers => "A train is stopped at buffers, off its timetable or unable to leave.",
            Self::Crossing => {
                "A level crossing was lowered by hand and has no route or train over it. Click it to raise it."
            }
        }
    }

    pub fn colour(self) -> LightColour {
        match self {
            Self::Crash | Self::Derail => LightColour::Red,
            Self::Spad => LightColour::Yellow,
            Self::Failed => LightColour::Orange,
            Self::CallOn => LightColour::Fuchsia,
            Self::SignalStop => LightColour::Green,
            Self::Buffers => LightColour::Cyan,
            Self::Crossing => LightColour::Amber,
        }
    }
}

/// why: RailOS reads one background colour per train, so a train raises at most
/// one light, the first that fits (`TrainUnit.cpp:10507`). A crash hides a
/// derail, which hides a SPAD, and so on.
///
/// Buffers raise attention only for a train on its timetable: it has stopped
/// somewhere it was not due, or it is due to leave and cannot (`TrainUnit.cpp:1246`,
/// `:1268`). A signaller-driven stop at buffers is the plain buffer colour.
pub fn train_attention(train: &TrainView) -> Option<AttentionLight> {
    match train.status {
        TrainStatus::Crashed => Some(AttentionLight::Crash),
        TrainStatus::Derailed => Some(AttentionLight::Derail),
        TrainStatus::Spad => Some(AttentionLight::Spad),
        _ if train.failed => Some(AttentionLight::Failed),
        TrainStatus::Waiting if train.calling_on_allowed => Some(AttentionLight::CallOn),
        TrainStatus::Waiting => match train.wait {
            Some(WaitReason::Signal) => Some(AttentionLight::SignalStop),
            Some(WaitReason::Buffers) if !train.signaller_control => Some(AttentionLight::Buffers),
            _ => None,
        },
        TrainStatus::Running | TrainStatus::Dwelling | TrainStatus::Finished => None,
    }
}

/// The lights that are lit, top to bottom.
///
/// why: a light shows while anything is in its state, so only presence matters.
pub fn attention_lights(view: Option<&SimView>) -> Vec<AttentionLight> {
    let Some(view) = view else {
        return Vec::new();
    };
    let lit = |light| {
        if light == AttentionLight::Crossing {
            view.level_crossings.iter().any(|lc| lc.forgotten)
        } else {
            view.trains
                .iter()
                .any(|train| train_attention(train) == Some(light))
        }
    };
    AttentionLight::ALL
        .into_iter()
        .filter(|&l| lit(l))
        .collect()
}

/// why: RailOS §12 (InterfaceUnit.cpp:11034). The lights flash while a train needs
/// the signaller and the clock is running; pausing or the switch stops the
/// flashing but leaves them lit.
pub fn lights_pulse(flash: bool, run: Option<RunState>) -> bool {
    flash && run == Some(RunState::Running)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashButton {
    pub label: &'static str,
    pub title: &'static str,
    pub pressed: bool,
}

pub fn flash_button(flash: bool) -> FlashButton {
    let (label, title) = if flash {
        ("Stop lights flashing", "Stop the lights flashing")
    } else {
        ("Flash lights", "Make the lights flash")
    };
    FlashButton {
        label,
        title,
        pressed: !flash,
    }
}

#[cfg(test)]
mod tests;
