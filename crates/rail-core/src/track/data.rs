//! What a piece of track is: its kind, subtype and fittings, as the map file holds them.

use serde::{Deserialize, Serialize};

use super::kind::{Subtype, TrackKind};
use super::signal_aspects::SignalAspect;
use crate::enums::{
    BridgeUnderpassType, BufferType, CrossoverType, CurvedType, DirectedType, ExitType,
    FlyoverType, LinkedType, SignalType, StraightType, SwitchType,
};

// why: the field order here is the order the file is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TrackData {
    Straight {
        subtype: StraightType,
        platform1: bool,
        platform2: bool,
        level_crossing: bool,
    },
    Directed {
        subtype: DirectedType,
        platform1: bool,
        platform2: bool,
    },
    Curved {
        subtype: CurvedType,
    },
    Linked {
        subtype: LinkedType,
    },
    Exit {
        subtype: ExitType,
    },
    Buffer {
        subtype: BufferType,
        platform1: bool,
        platform2: bool,
    },
    Signal {
        subtype: SignalType,
        aspect: i32,
        platform1: bool,
        platform2: bool,
    },
    BridgeUnderpass {
        subtype: BridgeUnderpassType,
        platform1: bool,
        platform2: bool,
    },
    Switch {
        subtype: SwitchType,
        platform1: bool,
        platform2: bool,
    },
    Crossover {
        subtype: CrossoverType,
    },
    Flyover {
        subtype: FlyoverType,
    },
}

/// Fittings for a new piece. A kind ignores those it cannot have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackDataOptions {
    pub platform1: bool,
    pub platform2: bool,
    pub level_crossing: bool,
    /// why: only the signal kind reads this; other kinds ignore it.
    pub aspect: i32,
}

impl Default for TrackDataOptions {
    fn default() -> Self {
        Self {
            platform1: false,
            platform2: false,
            level_crossing: false,
            aspect: SignalAspect::FourAspect.value(),
        }
    }
}

impl TrackData {
    pub fn new(subtype: Subtype) -> Self {
        Self::with_options(subtype, TrackDataOptions::default())
    }

    pub fn with_options(subtype: Subtype, options: TrackDataOptions) -> Self {
        let TrackDataOptions {
            platform1,
            platform2,
            level_crossing,
            aspect,
        } = options;
        match subtype {
            Subtype::Straight(subtype) => Self::Straight {
                subtype,
                platform1,
                platform2,
                level_crossing,
            },
            Subtype::Directed(subtype) => Self::Directed {
                subtype,
                platform1,
                platform2,
            },
            Subtype::Curved(subtype) => Self::Curved { subtype },
            Subtype::Linked(subtype) => Self::Linked { subtype },
            Subtype::Exit(subtype) => Self::Exit { subtype },
            Subtype::Buffer(subtype) => Self::Buffer {
                subtype,
                platform1,
                platform2,
            },
            Subtype::Signal(subtype) => Self::Signal {
                subtype,
                aspect,
                platform1,
                platform2,
            },
            Subtype::BridgeUnderpass(subtype) => Self::BridgeUnderpass {
                subtype,
                platform1,
                platform2,
            },
            Subtype::Switch(subtype) => Self::Switch {
                subtype,
                platform1,
                platform2,
            },
            Subtype::Crossover(subtype) => Self::Crossover { subtype },
            Subtype::Flyover(subtype) => Self::Flyover { subtype },
        }
    }

    /// The fittings this piece has, with the defaults for those its kind cannot have.
    pub fn options(&self) -> TrackDataOptions {
        let mut options = TrackDataOptions::default();
        if let Some((platform1, platform2)) = self.platforms() {
            options.platform1 = platform1;
            options.platform2 = platform2;
        }
        match *self {
            Self::Straight { level_crossing, .. } => options.level_crossing = level_crossing,
            Self::Signal { aspect, .. } => options.aspect = aspect,
            _ => {}
        }
        options
    }

    pub fn subtype(&self) -> Subtype {
        match *self {
            Self::Straight { subtype, .. } => Subtype::Straight(subtype),
            Self::Directed { subtype, .. } => Subtype::Directed(subtype),
            Self::Curved { subtype } => Subtype::Curved(subtype),
            Self::Linked { subtype } => Subtype::Linked(subtype),
            Self::Exit { subtype } => Subtype::Exit(subtype),
            Self::Buffer { subtype, .. } => Subtype::Buffer(subtype),
            Self::Signal { subtype, .. } => Subtype::Signal(subtype),
            Self::BridgeUnderpass { subtype, .. } => Subtype::BridgeUnderpass(subtype),
            Self::Switch { subtype, .. } => Subtype::Switch(subtype),
            Self::Crossover { subtype } => Subtype::Crossover(subtype),
            Self::Flyover { subtype } => Subtype::Flyover(subtype),
        }
    }

    pub fn kind(&self) -> TrackKind {
        self.subtype().kind()
    }

    /// `(platform1, platform2)`, or `None` for a kind that cannot have platforms.
    pub fn platforms(&self) -> Option<(bool, bool)> {
        match *self {
            Self::Straight {
                platform1,
                platform2,
                ..
            }
            | Self::Directed {
                platform1,
                platform2,
                ..
            }
            | Self::Buffer {
                platform1,
                platform2,
                ..
            }
            | Self::Signal {
                platform1,
                platform2,
                ..
            }
            | Self::BridgeUnderpass {
                platform1,
                platform2,
                ..
            }
            | Self::Switch {
                platform1,
                platform2,
                ..
            } => Some((platform1, platform2)),
            Self::Curved { .. }
            | Self::Linked { .. }
            | Self::Exit { .. }
            | Self::Crossover { .. }
            | Self::Flyover { .. } => None,
        }
    }

    pub fn platforms_mut(&mut self) -> Option<(&mut bool, &mut bool)> {
        match self {
            Self::Straight {
                platform1,
                platform2,
                ..
            }
            | Self::Directed {
                platform1,
                platform2,
                ..
            }
            | Self::Buffer {
                platform1,
                platform2,
                ..
            }
            | Self::Signal {
                platform1,
                platform2,
                ..
            }
            | Self::BridgeUnderpass {
                platform1,
                platform2,
                ..
            }
            | Self::Switch {
                platform1,
                platform2,
                ..
            } => Some((platform1, platform2)),
            Self::Curved { .. }
            | Self::Linked { .. }
            | Self::Exit { .. }
            | Self::Crossover { .. }
            | Self::Flyover { .. } => None,
        }
    }
}
