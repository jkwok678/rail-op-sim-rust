//! The link tables: which of the eight neighbours each piece joins, and how trains pass through.

use super::kind::{Subtype, TrackKind};
use crate::enums::{
    BridgeUnderpassType, BufferType, CrossoverType, CurvedType, DirectedType, ExitType,
    FlyoverType, LinkedType, SignalType, StraightType, SwitchType,
};

// why: link indices are the 3×3 neighbourhood, row-major from the top-left, and the centre is never a link.

/// why: index 4 is the cell itself in the 3×3 neighbourhood, so it is never a connection.
pub const LINK_CENTRE: u8 = 4;

const LAST_LINK: u8 = 8;

/// The link across the cell. A number that is not a link is returned unchanged.
pub fn opposite_link(link: u8) -> u8 {
    LAST_LINK.checked_sub(link).unwrap_or(link)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectedFlow {
    pub entry: u8,
    pub exit: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rail {
    pub a: u8,
    pub b: u8,
    /// why: the diverging leg of a switch, or the second path of a crossover — the one secondary speed and length describe.
    pub secondary: bool,
}

const fn straight_links(subtype: StraightType) -> [u8; 2] {
    match subtype {
        StraightType::StraightH => [3, 5],
        StraightType::StraightV => [1, 7],
        StraightType::StraightLeftUp => [0, 8],
        StraightType::StraightRightUp => [2, 6],
    }
}

const fn curved_links(subtype: CurvedType) -> [u8; 2] {
    match subtype {
        CurvedType::TightCurve1 => [5, 7],
        CurvedType::TightCurve2 => [3, 7],
        CurvedType::TightCurve3 => [1, 5],
        CurvedType::TightCurve4 => [1, 3],
        CurvedType::Curve1 => [5, 6],
        CurvedType::Curve2 => [3, 8],
        CurvedType::Curve3 => [0, 5],
        CurvedType::Curve4 => [2, 3],
        CurvedType::Curve5 => [1, 8],
        CurvedType::Curve6 => [1, 6],
        CurvedType::Curve7 => [2, 7],
        CurvedType::Curve8 => [0, 7],
    }
}

/// why: a switch may only route along a straight or curve; tight and split switches share a mask, so they are not looked up here.
fn is_geometric_pair(entry: u8, exit: u8) -> bool {
    let straights = StraightType::ALL.iter().map(|&s| straight_links(s));
    let curves = CurvedType::ALL.iter().map(|&s| curved_links(s));
    straights
        .chain(curves)
        .any(|[a, b]| joins([a, b], entry, exit))
}

fn joins([a, b]: [u8; 2], entry: u8, exit: u8) -> bool {
    (entry == a && exit == b) || (entry == b && exit == a)
}

/// why: tight and split switches that share a link mask differ in which way the curve goes, and the branch-to-branch pairing is not a rail.
const fn switch_pairs(subtype: SwitchType) -> Option<[[u8; 2]; 2]> {
    use SwitchType as S;
    match subtype {
        S::SwitchTight1 => Some([[3, 5], [1, 3]]),
        S::SwitchTight2 => Some([[3, 5], [1, 5]]),
        S::SwitchTight3 => Some([[3, 5], [3, 7]]),
        S::SwitchTight4 => Some([[3, 5], [5, 7]]),
        S::SwitchTight5 => Some([[1, 7], [3, 7]]),
        S::SwitchTight6 => Some([[1, 7], [5, 7]]),
        S::SwitchTight7 => Some([[1, 7], [1, 3]]),
        S::SwitchTight8 => Some([[1, 7], [1, 5]]),
        S::SwitchSplit1 => Some([[2, 3], [3, 8]]),
        S::SwitchSplit2 => Some([[0, 5], [5, 6]]),
        S::SwitchSplit3 => Some([[2, 3], [2, 7]]),
        S::SwitchSplit4 => Some([[1, 6], [5, 6]]),
        S::SwitchSplit5 => Some([[1, 8], [3, 8]]),
        S::SwitchSplit6 => Some([[0, 5], [0, 7]]),
        S::SwitchSplit7 => Some([[0, 7], [2, 7]]),
        S::SwitchSplit8 => Some([[1, 6], [1, 8]]),
        S::Switch1
        | S::Switch2
        | S::Switch3
        | S::Switch4
        | S::Switch5
        | S::Switch6
        | S::Switch7
        | S::Switch8
        | S::Switch9
        | S::Switch10
        | S::Switch11
        | S::Switch12
        | S::Switch13
        | S::Switch14
        | S::Switch15
        | S::Switch16 => None,
    }
}

impl Subtype {
    pub fn links(self) -> &'static [u8] {
        use BridgeUnderpassType as B;
        use BufferType as Bu;
        use CrossoverType as C;
        use DirectedType as D;
        use ExitType as E;
        use FlyoverType as F;
        use LinkedType as L;
        use SignalType as Si;
        use SwitchType as S;
        match self {
            Self::Straight(s) => match s {
                StraightType::StraightH => &[3, 5],
                StraightType::StraightV => &[1, 7],
                StraightType::StraightLeftUp => &[0, 8],
                StraightType::StraightRightUp => &[2, 6],
            },
            Self::Directed(s) => match s {
                D::DirectedLeft | D::DirectedRight => &[3, 5],
                D::DirectedUp | D::DirectedDown => &[1, 7],
                D::DirectedLeftUp | D::DirectedRightDown => &[0, 8],
                D::DirectedRightUp | D::DirectedLeftDown => &[2, 6],
            },
            Self::Curved(s) => match s {
                CurvedType::TightCurve1 => &[5, 7],
                CurvedType::TightCurve2 => &[3, 7],
                CurvedType::TightCurve3 => &[1, 5],
                CurvedType::TightCurve4 => &[1, 3],
                CurvedType::Curve1 => &[5, 6],
                CurvedType::Curve2 => &[3, 8],
                CurvedType::Curve3 => &[0, 5],
                CurvedType::Curve4 => &[2, 3],
                CurvedType::Curve5 => &[1, 8],
                CurvedType::Curve6 => &[1, 6],
                CurvedType::Curve7 => &[2, 7],
                CurvedType::Curve8 => &[0, 7],
            },
            Self::Linked(s) => match s {
                L::LinkLeft => &[5],
                L::LinkRight => &[3],
                L::LinkUp => &[7],
                L::LinkDown => &[1],
                L::LinkLeftUp => &[8],
                L::LinkRightDown => &[0],
                L::LinkLeftDown => &[2],
                L::LinkRightUp => &[6],
            },
            Self::Exit(s) => match s {
                E::ExitLeft => &[5],
                E::ExitRight => &[3],
                E::ExitUp => &[7],
                E::ExitDown => &[1],
                E::ExitLeftUp => &[8],
                E::ExitRightUp => &[6],
                E::ExitLeftDown => &[2],
                E::ExitRightDown => &[0],
            },
            Self::Buffer(s) => match s {
                Bu::BufferLeft => &[5],
                Bu::BufferRight => &[3],
                Bu::BufferUp => &[7],
                Bu::BufferDown => &[1],
                Bu::BufferLeftUp => &[8],
                Bu::BufferRightUp => &[6],
                Bu::BufferLeftDown => &[2],
                Bu::BufferRightDown => &[0],
            },
            Self::Signal(s) => match s {
                Si::SignalLeft | Si::SignalRight => &[3, 5],
                Si::SignalUp | Si::SignalDown => &[1, 7],
                Si::SignalLeftUp | Si::SignalRightDown => &[0, 8],
                Si::SignalRightUp | Si::SignalLeftDown => &[2, 6],
            },
            Self::BridgeUnderpass(s) => match s {
                B::Bridge1 | B::Underpass1 => &[3, 5],
                B::Bridge2 | B::Underpass2 => &[1, 7],
            },
            Self::Switch(s) => match s {
                S::SwitchTight1 | S::SwitchTight2 => &[1, 3, 5],
                S::SwitchTight3 | S::SwitchTight4 => &[3, 5, 7],
                S::SwitchTight5 | S::SwitchTight7 => &[1, 3, 7],
                S::SwitchTight6 | S::SwitchTight8 => &[1, 5, 7],
                S::SwitchSplit1 => &[2, 3, 8],
                S::SwitchSplit2 => &[0, 5, 6],
                S::SwitchSplit3 => &[2, 3, 7],
                S::SwitchSplit4 => &[1, 5, 6],
                S::SwitchSplit5 => &[1, 3, 8],
                S::SwitchSplit6 => &[0, 5, 7],
                S::SwitchSplit7 => &[0, 2, 7],
                S::SwitchSplit8 => &[1, 6, 8],
                S::Switch1 => &[2, 3, 5],
                S::Switch2 => &[0, 3, 5],
                S::Switch3 => &[3, 5, 8],
                S::Switch4 => &[3, 5, 6],
                S::Switch5 => &[0, 1, 7],
                S::Switch6 => &[1, 2, 7],
                S::Switch7 => &[1, 6, 7],
                S::Switch8 => &[1, 7, 8],
                S::Switch9 => &[0, 1, 8],
                S::Switch10 => &[1, 2, 6],
                S::Switch11 => &[2, 6, 7],
                S::Switch12 => &[0, 7, 8],
                S::Switch13 => &[0, 3, 8],
                S::Switch14 => &[2, 5, 6],
                S::Switch15 => &[2, 3, 6],
                S::Switch16 => &[0, 5, 8],
            },
            Self::Crossover(s) => match s {
                C::Crossover1 => &[1, 3, 5, 7],
                C::Crossover2 => &[0, 2, 6, 8],
                C::Crossover3 => &[0, 1, 7, 8],
                C::Crossover4 => &[1, 2, 6, 7],
                C::Crossover5 => &[0, 3, 5, 8],
                C::Crossover6 => &[2, 3, 5, 6],
            },
            Self::Flyover(s) => match s {
                F::Flyover1 | F::Flyover2 => &[1, 3, 5, 7],
                F::Flyover3 | F::Flyover4 => &[0, 2, 6, 8],
                F::Flyover5 | F::Flyover7 => &[0, 1, 7, 8],
                F::Flyover6 | F::Flyover8 => &[1, 2, 6, 7],
                F::Flyover9 | F::Flyover11 => &[0, 3, 5, 8],
                F::Flyover10 | F::Flyover12 => &[2, 3, 5, 6],
            },
        }
    }

    /// Which way a one-way piece's arrow points; `None` for other kinds.
    pub fn directed_flow(self) -> Option<DirectedFlow> {
        use DirectedType as D;
        // why: the arrow direction is not in the link mask — DIRECTEDLEFT and DIRECTEDRIGHT both occupy links [3, 5].
        let Self::Directed(subtype) = self else {
            return None;
        };
        let (entry, exit) = match subtype {
            D::DirectedLeft => (5, 3),
            D::DirectedRight => (3, 5),
            D::DirectedUp => (7, 1),
            D::DirectedDown => (1, 7),
            D::DirectedLeftUp => (8, 0),
            D::DirectedRightDown => (0, 8),
            D::DirectedRightUp => (6, 2),
            D::DirectedLeftDown => (2, 6),
        };
        Some(DirectedFlow { entry, exit })
    }

    /// The link a signal's trains leave through; `None` for other kinds.
    pub fn signal_facing_exit(self) -> Option<u8> {
        use SignalType as Si;
        // why: RailOS draws the signal on the driver's left, so SIGNALLEFT faces trains leaving through link 3.
        let Self::Signal(subtype) = self else {
            return None;
        };
        Some(match subtype {
            Si::SignalLeft => 3,
            Si::SignalRight => 5,
            Si::SignalUp => 1,
            Si::SignalDown => 7,
            Si::SignalLeftUp => 0,
            Si::SignalRightDown => 8,
            Si::SignalRightUp => 2,
            Si::SignalLeftDown => 6,
        })
    }

    /// why: the art draws this rail unbroken over the other. Trains run on both levels alike, so nothing but the drawing depends on it.
    pub fn flyover_top_links(self) -> Option<[u8; 2]> {
        use FlyoverType as F;
        let Self::Flyover(subtype) = self else {
            return None;
        };
        Some(match subtype {
            F::Flyover1 | F::Flyover5 | F::Flyover6 => [1, 7],
            F::Flyover2 | F::Flyover9 | F::Flyover10 => [3, 5],
            F::Flyover3 | F::Flyover7 | F::Flyover11 => [0, 8],
            F::Flyover4 | F::Flyover8 | F::Flyover12 => [2, 6],
        })
    }

    pub fn rails(self) -> Vec<Rail> {
        let links = self.links();
        let mut rails = Vec::new();
        for (i, &a) in links.iter().enumerate() {
            for &b in links.iter().skip(i + 1) {
                if is_traversable_link_pair(self, a, b, false) {
                    rails.push(Rail {
                        a,
                        b,
                        secondary: false,
                    });
                }
            }
        }
        if !self.kind().has_secondary_path() || rails.len() < 2 {
            return rails;
        }
        let main = if self.kind() == TrackKind::Switch {
            switch_main_rail_index(&rails)
        } else {
            // why: `min_by_key` keeps the first of equal rails.
            rails
                .iter()
                .enumerate()
                .min_by_key(|(_, r)| r.a.min(r.b))
                .map_or(0, |(i, _)| i)
        };
        for (i, rail) in rails.iter_mut().enumerate() {
            rail.secondary = i != main;
        }
        rails
    }
}

fn switch_main_rail_index(rails: &[Rail]) -> usize {
    if let Some(straight) = rails.iter().position(|r| r.b == opposite_link(r.a)) {
        return straight;
    }
    let [first, second, ..] = rails else {
        return 0;
    };
    let stem = if first.a == second.a || first.a == second.b {
        first.a
    } else {
        first.b
    };
    let far = |r: &Rail| if r.a == stem { r.b } else { r.a };
    usize::from(far(first) > far(second))
}

/// why: section selection ignores one-way arrows, and preferred directions do not, because a one-way arrow still occupies both links.
pub fn is_traversable_link_pair(
    subtype: Subtype,
    entry: u8,
    exit: u8,
    respect_one_way: bool,
) -> bool {
    if entry == exit {
        return false;
    }
    match subtype {
        Subtype::Crossover(_) | Subtype::Flyover(_) => {
            u16::from(entry) + u16::from(exit) == u16::from(LAST_LINK)
        }
        Subtype::Switch(switch) => match switch_pairs(switch) {
            Some(pairs) => pairs.into_iter().any(|pair| joins(pair, entry, exit)),
            None => is_geometric_pair(entry, exit),
        },
        Subtype::Directed(_) if respect_one_way => subtype
            .directed_flow()
            .is_none_or(|flow| entry == flow.entry && exit == flow.exit),
        _ => true,
    }
}
