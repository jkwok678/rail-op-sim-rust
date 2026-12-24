//! How many lights a signal can show.

/// why: the value is how many lights the signal can show; placement always starts on the most restrictive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignalAspect {
    Shunt,
    TwoAspect,
    ThreeAspect,
    FourAspect,
}

impl SignalAspect {
    pub const ALL: [Self; 4] = [
        Self::Shunt,
        Self::TwoAspect,
        Self::ThreeAspect,
        Self::FourAspect,
    ];

    pub const fn value(self) -> i32 {
        match self {
            Self::Shunt => 1,
            Self::TwoAspect => 2,
            Self::ThreeAspect => 3,
            Self::FourAspect => 4,
        }
    }

    pub fn from_value(value: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.value() == value)
    }
}
