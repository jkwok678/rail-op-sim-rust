//! The named variants of each piece, spelt as the map file spells them.

// why: the string values are the RailwayBuilder element.h and track.h names, so either side names the same subtype.

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown {expected}: {value}")]
pub struct UnknownName {
    pub expected: &'static str,
    pub value: String,
}

/// Declares a fieldless enum with its file spelling, in declaration order.
macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant,)+
        }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::enums::UnknownName;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err($crate::enums::UnknownName {
                        expected: stringify!($name),
                        value: value.to_owned(),
                    }),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

pub(crate) use string_enum;

string_enum! {
    ParapetType {
        Parapet1 => "PARAPET1",
        Parapet2 => "PARAPET2",
        Parapet3 => "PARAPET3",
        Parapet4 => "PARAPET4",
        Parapet5 => "PARAPET5",
        Parapet6 => "PARAPET6",
        Parapet7 => "PARAPET7",
        Parapet8 => "PARAPET8",
        Parapet9 => "PARAPET9",
        Parapet10 => "PARAPET10",
        Parapet11 => "PARAPET11",
        Parapet12 => "PARAPET12",
        Parapet13 => "PARAPET13",
        Parapet14 => "PARAPET14",
        Parapet15 => "PARAPET15",
        Parapet16 => "PARAPET16",
        Parapet17 => "PARAPET17",
        Parapet18 => "PARAPET18",
        Parapet19 => "PARAPET19",
        Parapet20 => "PARAPET20",
        Parapet21 => "PARAPET21",
        Parapet22 => "PARAPET22",
        Parapet23 => "PARAPET23",
        Parapet24 => "PARAPET24",
        Parapet25 => "PARAPET25",
        Parapet26 => "PARAPET26",
        Parapet27 => "PARAPET27",
        Parapet28 => "PARAPET28",
    }
}

string_enum! {
    Platform {
        Left => "LEFT",
        Right => "RIGHT",
        Up => "UP",
        Down => "DOWN",
    }
}

string_enum! {
    StraightType {
        StraightH => "STRAIGHTH",
        StraightV => "STRAIGHTV",
        StraightLeftUp => "STRAIGHTLEFTUP",
        StraightRightUp => "STRAIGHTRIGHTUP",
    }
}

string_enum! {
    DirectedType {
        DirectedLeft => "DIRECTEDLEFT",
        DirectedRight => "DIRECTEDRIGHT",
        DirectedUp => "DIRECTEDUP",
        DirectedDown => "DIRECTEDDOWN",
        DirectedRightUp => "DIRECTEDRIGHTUP",
        DirectedLeftUp => "DIRECTEDLEFTUP",
        DirectedLeftDown => "DIRECTEDLEFTDOWN",
        DirectedRightDown => "DIRECTEDRIGHTDOWN",
    }
}

string_enum! {
    /// why: the first four are 90° turns and the last eight are 135°, matching track.h's two curve families.
    CurvedType {
        TightCurve1 => "TIGHTCURVE1",
        TightCurve2 => "TIGHTCURVE2",
        TightCurve3 => "TIGHTCURVE3",
        TightCurve4 => "TIGHTCURVE4",
        Curve1 => "CURVE1",
        Curve2 => "CURVE2",
        Curve3 => "CURVE3",
        Curve4 => "CURVE4",
        Curve5 => "CURVE5",
        Curve6 => "CURVE6",
        Curve7 => "CURVE7",
        Curve8 => "CURVE8",
    }
}

string_enum! {
    LinkedType {
        LinkLeft => "LINKLEFT",
        LinkRight => "LINKRIGHT",
        LinkDown => "LINKDOWN",
        LinkUp => "LINKUP",
        LinkLeftUp => "LINKLEFTUP",
        LinkRightUp => "LINKRIGHTUP",
        LinkLeftDown => "LINKLEFTDOWN",
        LinkRightDown => "LINKRIGHTDOWN",
    }
}

string_enum! {
    ExitType {
        ExitLeft => "EXITLEFT",
        ExitRight => "EXITRIGHT",
        ExitDown => "EXITDOWN",
        ExitUp => "EXITUP",
        ExitLeftUp => "EXITLEFTUP",
        ExitRightUp => "EXITRIGHTUP",
        ExitLeftDown => "EXITLEFTDOWN",
        ExitRightDown => "EXITRIGHTDOWN",
    }
}

string_enum! {
    BufferType {
        BufferLeft => "BUFFERLEFT",
        BufferRight => "BUFFERRIGHT",
        BufferDown => "BUFFERDOWN",
        BufferUp => "BUFFERUP",
        BufferLeftUp => "BUFFERLEFTUP",
        BufferRightUp => "BUFFERRIGHTUP",
        BufferLeftDown => "BUFFERLEFTDOWN",
        BufferRightDown => "BUFFERRIGHTDOWN",
    }
}

string_enum! {
    SignalType {
        SignalLeft => "SIGNALLEFT",
        SignalRight => "SIGNALRIGHT",
        SignalDown => "SIGNALDOWN",
        SignalUp => "SIGNALUP",
        SignalLeftUp => "SIGNALLEFTUP",
        SignalRightUp => "SIGNALRIGHTUP",
        SignalLeftDown => "SIGNALLEFTDOWN",
        SignalRightDown => "SIGNALRIGHTDOWN",
    }
}

string_enum! {
    BridgeUnderpassType {
        Bridge1 => "BRIDGE1",
        Bridge2 => "BRIDGE2",
        Underpass1 => "UNDERPASS1",
        Underpass2 => "UNDERPASS2",
    }
}

string_enum! {
    /// why: eight tight 90°, eight split, then sixteen 135° switches, in track.h's order.
    SwitchType {
        SwitchTight1 => "SWITCHTIGHT1",
        SwitchTight2 => "SWITCHTIGHT2",
        SwitchTight3 => "SWITCHTIGHT3",
        SwitchTight4 => "SWITCHTIGHT4",
        SwitchTight5 => "SWITCHTIGHT5",
        SwitchTight6 => "SWITCHTIGHT6",
        SwitchTight7 => "SWITCHTIGHT7",
        SwitchTight8 => "SWITCHTIGHT8",
        SwitchSplit1 => "SWITCHSPLIT1",
        SwitchSplit2 => "SWITCHSPLIT2",
        SwitchSplit3 => "SWITCHSPLIT3",
        SwitchSplit4 => "SWITCHSPLIT4",
        SwitchSplit5 => "SWITCHSPLIT5",
        SwitchSplit6 => "SWITCHSPLIT6",
        SwitchSplit7 => "SWITCHSPLIT7",
        SwitchSplit8 => "SWITCHSPLIT8",
        Switch1 => "SWITCH1",
        Switch2 => "SWITCH2",
        Switch3 => "SWITCH3",
        Switch4 => "SWITCH4",
        Switch5 => "SWITCH5",
        Switch6 => "SWITCH6",
        Switch7 => "SWITCH7",
        Switch8 => "SWITCH8",
        Switch9 => "SWITCH9",
        Switch10 => "SWITCH10",
        Switch11 => "SWITCH11",
        Switch12 => "SWITCH12",
        Switch13 => "SWITCH13",
        Switch14 => "SWITCH14",
        Switch15 => "SWITCH15",
        Switch16 => "SWITCH16",
    }
}

string_enum! {
    CrossoverType {
        Crossover1 => "CROSSOVER1",
        Crossover2 => "CROSSOVER2",
        Crossover3 => "CROSSOVER3",
        Crossover4 => "CROSSOVER4",
        Crossover5 => "CROSSOVER5",
        Crossover6 => "CROSSOVER6",
    }
}

string_enum! {
    FlyoverType {
        Flyover1 => "FLYOVER1",
        Flyover2 => "FLYOVER2",
        Flyover3 => "FLYOVER3",
        Flyover4 => "FLYOVER4",
        Flyover5 => "FLYOVER5",
        Flyover6 => "FLYOVER6",
        Flyover7 => "FLYOVER7",
        Flyover8 => "FLYOVER8",
        Flyover9 => "FLYOVER9",
        Flyover10 => "FLYOVER10",
        Flyover11 => "FLYOVER11",
        Flyover12 => "FLYOVER12",
    }
}

#[cfg(test)]
mod tests;
