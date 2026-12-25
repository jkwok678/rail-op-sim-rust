//! Which side of the cell each of a piece's two platforms is on.

use super::kind::Subtype;
use crate::enums::{
    BridgeUnderpassType as B, BufferType as Bu, DirectedType as D, Platform, SignalType as Si,
    StraightType as St, SwitchType as S,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformSlots {
    pub platform1: Option<Platform>,
    pub platform2: Option<Platform>,
}

const HORIZONTAL: PlatformSlots = PlatformSlots {
    platform1: Some(Platform::Up),
    platform2: Some(Platform::Down),
};
const VERTICAL: PlatformSlots = PlatformSlots {
    platform1: Some(Platform::Left),
    platform2: Some(Platform::Right),
};
const UP_ONLY: PlatformSlots = PlatformSlots {
    platform1: Some(Platform::Up),
    platform2: None,
};
const DOWN_ONLY: PlatformSlots = PlatformSlots {
    platform1: None,
    platform2: Some(Platform::Down),
};
const LEFT_ONLY: PlatformSlots = PlatformSlots {
    platform1: Some(Platform::Left),
    platform2: None,
};
const RIGHT_ONLY: PlatformSlots = PlatformSlots {
    platform1: None,
    platform2: Some(Platform::Right),
};

impl Subtype {
    pub fn platform_slots(self) -> Option<PlatformSlots> {
        match self {
            Self::Straight(St::StraightH)
            | Self::Directed(D::DirectedLeft | D::DirectedRight)
            | Self::Buffer(Bu::BufferLeft | Bu::BufferRight)
            | Self::Signal(Si::SignalLeft | Si::SignalRight)
            | Self::BridgeUnderpass(B::Bridge1 | B::Underpass1) => Some(HORIZONTAL),
            Self::Straight(St::StraightV)
            | Self::Directed(D::DirectedUp | D::DirectedDown)
            | Self::Buffer(Bu::BufferUp | Bu::BufferDown)
            | Self::Signal(Si::SignalUp | Si::SignalDown)
            | Self::BridgeUnderpass(B::Bridge2 | B::Underpass2) => Some(VERTICAL),
            Self::Switch(S::SwitchTight1 | S::SwitchTight2 | S::Switch1 | S::Switch2) => {
                Some(DOWN_ONLY)
            }
            Self::Switch(S::SwitchTight3 | S::SwitchTight4 | S::Switch3 | S::Switch4) => {
                Some(UP_ONLY)
            }
            Self::Switch(S::SwitchTight5 | S::SwitchTight7 | S::Switch5 | S::Switch7) => {
                Some(RIGHT_ONLY)
            }
            Self::Switch(S::SwitchTight6 | S::SwitchTight8 | S::Switch6 | S::Switch8) => {
                Some(LEFT_ONLY)
            }
            Self::Straight(St::StraightLeftUp | St::StraightRightUp)
            | Self::Directed(
                D::DirectedRightUp | D::DirectedLeftUp | D::DirectedLeftDown | D::DirectedRightDown,
            )
            | Self::Buffer(
                Bu::BufferLeftUp | Bu::BufferRightUp | Bu::BufferLeftDown | Bu::BufferRightDown,
            )
            | Self::Signal(
                Si::SignalLeftUp | Si::SignalRightUp | Si::SignalLeftDown | Si::SignalRightDown,
            )
            | Self::Switch(
                S::SwitchSplit1
                | S::SwitchSplit2
                | S::SwitchSplit3
                | S::SwitchSplit4
                | S::SwitchSplit5
                | S::SwitchSplit6
                | S::SwitchSplit7
                | S::SwitchSplit8
                | S::Switch9
                | S::Switch10
                | S::Switch11
                | S::Switch12
                | S::Switch13
                | S::Switch14
                | S::Switch15
                | S::Switch16,
            )
            | Self::Curved(_)
            | Self::Linked(_)
            | Self::Exit(_)
            | Self::Crossover(_)
            | Self::Flyover(_) => None,
        }
    }
}
