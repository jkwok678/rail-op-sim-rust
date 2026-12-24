//! The kinds of track, and a single name for a kind with its subtype.

use crate::enums::{
    BridgeUnderpassType, BufferType, CrossoverType, CurvedType, DirectedType, ExitType,
    FlyoverType, LinkedType, SignalType, StraightType, SwitchType, string_enum,
};

string_enum! {
    TrackKind {
        Straight => "straight",
        Directed => "directed",
        Curved => "curved",
        Linked => "linked",
        Exit => "exit",
        Buffer => "buffer",
        Signal => "signal",
        BridgeUnderpass => "bridgeUnderpass",
        Switch => "switch",
        Crossover => "crossover",
        Flyover => "flyover",
    }
}

/// A kind of track together with one of its subtypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Subtype {
    Straight(StraightType),
    Directed(DirectedType),
    Curved(CurvedType),
    Linked(LinkedType),
    Exit(ExitType),
    Buffer(BufferType),
    Signal(SignalType),
    BridgeUnderpass(BridgeUnderpassType),
    Switch(SwitchType),
    Crossover(CrossoverType),
    Flyover(FlyoverType),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TrackDataError {
    #[error("Unknown track kind: {0}")]
    UnknownKind(String),
    #[error(
        "Invalid subtype \"{subtype}\" for track kind \"{kind}\". Ensure the subtype matches the kind."
    )]
    InvalidSubtype { kind: TrackKind, subtype: String },
}

impl Subtype {
    pub fn kind(self) -> TrackKind {
        match self {
            Self::Straight(_) => TrackKind::Straight,
            Self::Directed(_) => TrackKind::Directed,
            Self::Curved(_) => TrackKind::Curved,
            Self::Linked(_) => TrackKind::Linked,
            Self::Exit(_) => TrackKind::Exit,
            Self::Buffer(_) => TrackKind::Buffer,
            Self::Signal(_) => TrackKind::Signal,
            Self::BridgeUnderpass(_) => TrackKind::BridgeUnderpass,
            Self::Switch(_) => TrackKind::Switch,
            Self::Crossover(_) => TrackKind::Crossover,
            Self::Flyover(_) => TrackKind::Flyover,
        }
    }

    /// The subtype's name in the map file, without the kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Straight(s) => s.as_str(),
            Self::Directed(s) => s.as_str(),
            Self::Curved(s) => s.as_str(),
            Self::Linked(s) => s.as_str(),
            Self::Exit(s) => s.as_str(),
            Self::Buffer(s) => s.as_str(),
            Self::Signal(s) => s.as_str(),
            Self::BridgeUnderpass(s) => s.as_str(),
            Self::Switch(s) => s.as_str(),
            Self::Crossover(s) => s.as_str(),
            Self::Flyover(s) => s.as_str(),
        }
    }

    /// Every subtype of a kind, in declaration order.
    pub fn of_kind(kind: TrackKind) -> Vec<Self> {
        fn wrap<T: Copy>(all: &[T], f: fn(T) -> Subtype) -> Vec<Subtype> {
            all.iter().copied().map(f).collect()
        }
        match kind {
            TrackKind::Straight => wrap(StraightType::ALL, Self::Straight),
            TrackKind::Directed => wrap(DirectedType::ALL, Self::Directed),
            TrackKind::Curved => wrap(CurvedType::ALL, Self::Curved),
            TrackKind::Linked => wrap(LinkedType::ALL, Self::Linked),
            TrackKind::Exit => wrap(ExitType::ALL, Self::Exit),
            TrackKind::Buffer => wrap(BufferType::ALL, Self::Buffer),
            TrackKind::Signal => wrap(SignalType::ALL, Self::Signal),
            TrackKind::BridgeUnderpass => wrap(BridgeUnderpassType::ALL, Self::BridgeUnderpass),
            TrackKind::Switch => wrap(SwitchType::ALL, Self::Switch),
            TrackKind::Crossover => wrap(CrossoverType::ALL, Self::Crossover),
            TrackKind::Flyover => wrap(FlyoverType::ALL, Self::Flyover),
        }
    }

    /// Reads a subtype name already known to belong to `kind`.
    pub fn of(kind: TrackKind, subtype: &str) -> Result<Self, TrackDataError> {
        let found = match kind {
            TrackKind::Straight => subtype.parse().map(Self::Straight),
            TrackKind::Directed => subtype.parse().map(Self::Directed),
            TrackKind::Curved => subtype.parse().map(Self::Curved),
            TrackKind::Linked => subtype.parse().map(Self::Linked),
            TrackKind::Exit => subtype.parse().map(Self::Exit),
            TrackKind::Buffer => subtype.parse().map(Self::Buffer),
            TrackKind::Signal => subtype.parse().map(Self::Signal),
            TrackKind::BridgeUnderpass => subtype.parse().map(Self::BridgeUnderpass),
            TrackKind::Switch => subtype.parse().map(Self::Switch),
            TrackKind::Crossover => subtype.parse().map(Self::Crossover),
            TrackKind::Flyover => subtype.parse().map(Self::Flyover),
        };
        found.map_err(|_| TrackDataError::InvalidSubtype {
            kind,
            subtype: subtype.to_owned(),
        })
    }

    pub fn parse(kind: &str, subtype: &str) -> Result<Self, TrackDataError> {
        let kind = kind
            .parse()
            .map_err(|_| TrackDataError::UnknownKind(kind.to_owned()))?;
        Self::of(kind, subtype)
    }

    pub fn can_add_named_location(self) -> bool {
        self.kind()
            .meta()
            .can_add_named_location_subtypes
            .contains(&self)
    }

    /// The short code of the save format.
    pub fn code(self) -> &'static str {
        match self {
            Self::Straight(s) => match s {
                StraightType::StraightH => "SH",
                StraightType::StraightV => "SV",
                StraightType::StraightLeftUp => "SLU",
                StraightType::StraightRightUp => "SRU",
            },
            Self::Directed(s) => match s {
                DirectedType::DirectedLeft => "DL",
                DirectedType::DirectedRight => "DR",
                DirectedType::DirectedUp => "DU",
                DirectedType::DirectedDown => "DD",
                DirectedType::DirectedLeftUp => "DLU",
                DirectedType::DirectedRightUp => "DRU",
                DirectedType::DirectedLeftDown => "DLD",
                DirectedType::DirectedRightDown => "DRD",
            },
            Self::Curved(s) => match s {
                CurvedType::TightCurve1 => "TC1",
                CurvedType::TightCurve2 => "TC2",
                CurvedType::TightCurve3 => "TC3",
                CurvedType::TightCurve4 => "TC4",
                CurvedType::Curve1 => "C1",
                CurvedType::Curve2 => "C2",
                CurvedType::Curve3 => "C3",
                CurvedType::Curve4 => "C4",
                CurvedType::Curve5 => "C5",
                CurvedType::Curve6 => "C6",
                CurvedType::Curve7 => "C7",
                CurvedType::Curve8 => "C8",
            },
            Self::Linked(s) => match s {
                LinkedType::LinkLeft => "LL",
                LinkedType::LinkRight => "LR",
                LinkedType::LinkUp => "LU",
                LinkedType::LinkDown => "LD",
                LinkedType::LinkLeftUp => "LLU",
                LinkedType::LinkRightUp => "LRU",
                LinkedType::LinkLeftDown => "LLD",
                LinkedType::LinkRightDown => "LRD",
            },
            Self::Exit(s) => match s {
                ExitType::ExitLeft => "EL",
                ExitType::ExitRight => "ER",
                ExitType::ExitUp => "EU",
                ExitType::ExitDown => "ED",
                ExitType::ExitLeftUp => "ELU",
                ExitType::ExitRightUp => "ERU",
                ExitType::ExitLeftDown => "ELD",
                ExitType::ExitRightDown => "ERD",
            },
            Self::Buffer(s) => match s {
                BufferType::BufferLeft => "BL",
                BufferType::BufferRight => "BR",
                BufferType::BufferUp => "BU",
                BufferType::BufferDown => "BD",
                BufferType::BufferLeftUp => "BLU",
                BufferType::BufferRightUp => "BRU",
                BufferType::BufferLeftDown => "BLD",
                BufferType::BufferRightDown => "BRD",
            },
            Self::Signal(s) => match s {
                SignalType::SignalLeft => "SIGL",
                SignalType::SignalRight => "SIGR",
                SignalType::SignalUp => "SIGU",
                SignalType::SignalDown => "SIGD",
                SignalType::SignalLeftUp => "SIGLU",
                SignalType::SignalRightUp => "SIGRU",
                SignalType::SignalLeftDown => "SIGLD",
                SignalType::SignalRightDown => "SIGRD",
            },
            Self::BridgeUnderpass(s) => match s {
                BridgeUnderpassType::Bridge1 => "BR1",
                BridgeUnderpassType::Bridge2 => "BR2",
                BridgeUnderpassType::Underpass1 => "UP1",
                BridgeUnderpassType::Underpass2 => "UP2",
            },
            Self::Switch(s) => match s {
                SwitchType::SwitchTight1 => "SWT1",
                SwitchType::SwitchTight2 => "SWT2",
                SwitchType::SwitchTight3 => "SWT3",
                SwitchType::SwitchTight4 => "SWT4",
                SwitchType::SwitchTight5 => "SWT5",
                SwitchType::SwitchTight6 => "SWT6",
                SwitchType::SwitchTight7 => "SWT7",
                SwitchType::SwitchTight8 => "SWT8",
                SwitchType::SwitchSplit1 => "SWS1",
                SwitchType::SwitchSplit2 => "SWS2",
                SwitchType::SwitchSplit3 => "SWS3",
                SwitchType::SwitchSplit4 => "SWS4",
                SwitchType::SwitchSplit5 => "SWS5",
                SwitchType::SwitchSplit6 => "SWS6",
                SwitchType::SwitchSplit7 => "SWS7",
                SwitchType::SwitchSplit8 => "SWS8",
                SwitchType::Switch1 => "SW1",
                SwitchType::Switch2 => "SW2",
                SwitchType::Switch3 => "SW3",
                SwitchType::Switch4 => "SW4",
                SwitchType::Switch5 => "SW5",
                SwitchType::Switch6 => "SW6",
                SwitchType::Switch7 => "SW7",
                SwitchType::Switch8 => "SW8",
                SwitchType::Switch9 => "SW9",
                SwitchType::Switch10 => "SW10",
                SwitchType::Switch11 => "SW11",
                SwitchType::Switch12 => "SW12",
                SwitchType::Switch13 => "SW13",
                SwitchType::Switch14 => "SW14",
                SwitchType::Switch15 => "SW15",
                SwitchType::Switch16 => "SW16",
            },
            Self::Crossover(s) => match s {
                CrossoverType::Crossover1 => "CR1",
                CrossoverType::Crossover2 => "CR2",
                CrossoverType::Crossover3 => "CR3",
                CrossoverType::Crossover4 => "CR4",
                CrossoverType::Crossover5 => "CR5",
                CrossoverType::Crossover6 => "CR6",
            },
            Self::Flyover(s) => match s {
                FlyoverType::Flyover1 => "F1",
                FlyoverType::Flyover2 => "F2",
                FlyoverType::Flyover3 => "F3",
                FlyoverType::Flyover4 => "F4",
                FlyoverType::Flyover5 => "F5",
                FlyoverType::Flyover6 => "F6",
                FlyoverType::Flyover7 => "F7",
                FlyoverType::Flyover8 => "F8",
                FlyoverType::Flyover9 => "F9",
                FlyoverType::Flyover10 => "F10",
                FlyoverType::Flyover11 => "F11",
                FlyoverType::Flyover12 => "F12",
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindMeta {
    pub has_secondary_path: bool,
    pub supports_platforms: bool,
    pub supports_level_crossing: bool,
    pub can_add_named_location_subtypes: &'static [Subtype],
}

const PLAIN: KindMeta = KindMeta {
    has_secondary_path: false,
    supports_platforms: false,
    supports_level_crossing: false,
    can_add_named_location_subtypes: &[],
};

const STRAIGHT_META: KindMeta = KindMeta {
    supports_platforms: true,
    supports_level_crossing: true,
    can_add_named_location_subtypes: &[
        Subtype::Straight(StraightType::StraightH),
        Subtype::Straight(StraightType::StraightV),
    ],
    ..PLAIN
};

const DIRECTED_META: KindMeta = KindMeta {
    supports_platforms: true,
    can_add_named_location_subtypes: &[
        Subtype::Directed(DirectedType::DirectedLeft),
        Subtype::Directed(DirectedType::DirectedRight),
        Subtype::Directed(DirectedType::DirectedUp),
        Subtype::Directed(DirectedType::DirectedDown),
    ],
    ..PLAIN
};

const CURVED_META: KindMeta = KindMeta {
    can_add_named_location_subtypes: &[
        Subtype::Curved(CurvedType::Curve1),
        Subtype::Curved(CurvedType::Curve2),
        Subtype::Curved(CurvedType::Curve3),
        Subtype::Curved(CurvedType::Curve4),
        Subtype::Curved(CurvedType::Curve5),
        Subtype::Curved(CurvedType::Curve6),
        Subtype::Curved(CurvedType::Curve7),
        Subtype::Curved(CurvedType::Curve8),
    ],
    ..PLAIN
};

const EXIT_META: KindMeta = KindMeta {
    can_add_named_location_subtypes: &[
        Subtype::Exit(ExitType::ExitLeft),
        Subtype::Exit(ExitType::ExitRight),
        Subtype::Exit(ExitType::ExitUp),
        Subtype::Exit(ExitType::ExitDown),
    ],
    ..PLAIN
};

const BUFFER_META: KindMeta = KindMeta {
    supports_platforms: true,
    can_add_named_location_subtypes: &[
        Subtype::Buffer(BufferType::BufferLeft),
        Subtype::Buffer(BufferType::BufferRight),
        Subtype::Buffer(BufferType::BufferUp),
        Subtype::Buffer(BufferType::BufferDown),
    ],
    ..PLAIN
};

// why: RailOS names timing points at signals, so the straight ones take a location.
const SIGNAL_META: KindMeta = KindMeta {
    supports_platforms: true,
    can_add_named_location_subtypes: &[
        Subtype::Signal(SignalType::SignalLeft),
        Subtype::Signal(SignalType::SignalRight),
        Subtype::Signal(SignalType::SignalUp),
        Subtype::Signal(SignalType::SignalDown),
    ],
    ..PLAIN
};

const BRIDGE_UNDERPASS_META: KindMeta = KindMeta {
    supports_platforms: true,
    ..PLAIN
};

const SWITCH_META: KindMeta = KindMeta {
    has_secondary_path: true,
    supports_platforms: true,
    ..PLAIN
};

const TWO_PATH_META: KindMeta = KindMeta {
    has_secondary_path: true,
    ..PLAIN
};

impl TrackKind {
    pub fn meta(self) -> &'static KindMeta {
        match self {
            Self::Straight => &STRAIGHT_META,
            Self::Directed => &DIRECTED_META,
            Self::Curved => &CURVED_META,
            Self::Linked => &PLAIN,
            Self::Exit => &EXIT_META,
            Self::Buffer => &BUFFER_META,
            Self::Signal => &SIGNAL_META,
            Self::BridgeUnderpass => &BRIDGE_UNDERPASS_META,
            Self::Switch => &SWITCH_META,
            Self::Crossover | Self::Flyover => &TWO_PATH_META,
        }
    }

    pub fn has_secondary_path(self) -> bool {
        self.meta().has_secondary_path
    }

    pub fn supports_platforms(self) -> bool {
        self.meta().supports_platforms
    }

    pub fn supports_level_crossing(self) -> bool {
        self.meta().supports_level_crossing
    }
}
