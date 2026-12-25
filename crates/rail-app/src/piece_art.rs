//! Which art each thing on the map shows, looked up once so that a frame never searches by name.

use rail_core::{
    enums::{ParapetType, Platform},
    track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_editor::pieces::Piece;

use crate::art::{ArtError, ArtId, ArtLibrary};

/// The direction part of a subtype's name, as the file names spell it.
const DIRECTIONS: [(&str, &str); 8] = [
    ("LEFT", "Left"),
    ("RIGHT", "Right"),
    ("UP", "Up"),
    ("DOWN", "Down"),
    ("LEFTUP", "LeftUp"),
    ("RIGHTUP", "RightUp"),
    ("LEFTDOWN", "LeftDown"),
    ("RIGHTDOWN", "RightDown"),
];

/// A subtype's family as the map file and as the art files spell it. The longer
/// of two that start alike comes first.
const FAMILIES: [(&str, &str); 15] = [
    ("STRAIGHT", "straight"),
    ("DIRECTED", "direct"),
    ("TIGHTCURVE", "tightCurve"),
    ("CURVE", "curve"),
    ("LINK", "link"),
    ("EXIT", "exit"),
    ("BUFFER", "buffer"),
    ("SIGNAL", "signal"),
    ("BRIDGE", "bridge"),
    ("UNDERPASS", "underpass"),
    ("SWITCHTIGHT", "switchTight"),
    ("SWITCHSPLIT", "switchSplit"),
    ("SWITCH", "switch"),
    ("CROSSOVER", "crossover"),
    ("FLYOVER", "flyover"),
];

/// The two files a subtype can show: its usual one, then the one for an
/// unpaired link, an unnamed bridge or a shunt signal.
fn files(subtype: Subtype) -> [String; 2] {
    let name = subtype.as_str();
    let (family, rest) = FAMILIES
        .iter()
        .find_map(|&(upper, file)| Some((file, name.strip_prefix(upper)?)))
        .unwrap_or(("", name));
    // why: what is not a direction is a number, or the H or V of a straight.
    let rest = DIRECTIONS
        .iter()
        .find(|&&(upper, _)| upper == rest)
        .map_or(rest, |&(_, file)| file);
    match subtype.kind() {
        TrackKind::Linked => [
            format!("{family}{rest}Set.svg"),
            format!("{family}{rest}Unset.svg"),
        ],
        TrackKind::BridgeUnderpass => [
            format!("{family}Set{rest}.svg"),
            format!("{family}Unset{rest}.svg"),
        ],
        TrackKind::Signal => [format!("{family}{rest}.svg"), format!("shunt{rest}Red.svg")],
        TrackKind::Straight
        | TrackKind::Directed
        | TrackKind::Curved
        | TrackKind::Exit
        | TrackKind::Buffer
        | TrackKind::Switch
        | TrackKind::Crossover
        | TrackKind::Flyover => [format!("{family}{rest}.svg"), format!("{family}{rest}.svg")],
    }
}

/// What a piece's art depends on besides its data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PieceFlags {
    /// The track itself has a name. A named location riding on it does not count.
    pub named: bool,
    /// It is a link paired with another.
    pub linked: bool,
}

/// The art of one piece of track, which fills its cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackArt {
    pub base: Option<ArtId>,
    /// In the order of the piece's two platform slots.
    pub platforms: [Option<ArtId>; 2],
    /// why: the web app draws a bridge twice, the second time over its platforms.
    pub bridge: Option<ArtId>,
    pub crossing: Option<ArtId>,
}

impl TrackArt {
    /// From bottom to top.
    pub fn layers(self) -> impl Iterator<Item = ArtId> {
        let [first, second] = self.platforms;
        [self.base, first, second, self.bridge, self.crossing]
            .into_iter()
            .flatten()
    }
}

#[derive(Clone, Debug)]
pub struct PieceArt {
    /// By kind, then by subtype, both in declaration order.
    tracks: Vec<Vec<[ArtId; 2]>>,
    /// By side, then unnamed and named.
    platforms: Vec<[ArtId; 2]>,
    parapets: Vec<ArtId>,
    locations: [ArtId; 2],
    concourses: [ArtId; 2],
    /// Across a horizontal track, a vertical one, and any other.
    crossings: [ArtId; 3],
}

impl PieceArt {
    pub fn new(art: &ArtLibrary) -> Result<Self, ArtError> {
        let pair = |first: &str, second: &str| -> Result<[ArtId; 2], ArtError> {
            Ok([art.id(first)?, art.id(second)?])
        };
        let tracks = TrackKind::ALL
            .iter()
            .map(|&kind| {
                Subtype::of_kind(kind)
                    .into_iter()
                    .map(|subtype| {
                        let [usual, other] = files(subtype);
                        pair(&usual, &other)
                    })
                    .collect()
            })
            .collect::<Result<_, _>>()?;
        let platforms = Platform::ALL
            .iter()
            .map(|side| {
                let side = match side {
                    Platform::Left => "Left",
                    Platform::Right => "Right",
                    Platform::Up => "Up",
                    Platform::Down => "Down",
                };
                pair(
                    &format!("platform{side}Unset.svg"),
                    &format!("platform{side}Set.svg"),
                )
            })
            .collect::<Result<_, _>>()?;
        let parapets = (1..=ParapetType::ALL.len())
            .map(|number| art.id(&format!("parapet{number}.svg")))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            tracks,
            platforms,
            parapets,
            locations: pair("namedLocationUnset.svg", "namedLocationSet.svg")?,
            concourses: pair("concourseUnset.svg", "concourseSet.svg")?,
            crossings: [
                art.id("levelCrossingH.svg")?,
                art.id("levelCrossingV.svg")?,
                // why: a diagonal has no crossing art, so the web app shows the palette's icon.
                art.id("levelCrossingIcon.svg")?,
            ],
        })
    }

    pub fn track(&self, data: &TrackData, flags: PieceFlags) -> TrackArt {
        let subtype = data.subtype();
        let pair = self
            .tracks
            .get(subtype.kind() as usize)
            .and_then(|kind| kind.get(ordinal(subtype)));
        let alternate = match *data {
            TrackData::Linked { .. } => !flags.linked,
            TrackData::BridgeUnderpass { .. } => !flags.named,
            TrackData::Signal { aspect, .. } => aspect == SignalAspect::Shunt.value(),
            TrackData::Straight { .. }
            | TrackData::Directed { .. }
            | TrackData::Curved { .. }
            | TrackData::Exit { .. }
            | TrackData::Buffer { .. }
            | TrackData::Switch { .. }
            | TrackData::Crossover { .. }
            | TrackData::Flyover { .. } => false,
        };
        let base = pair.map(|&[usual, other]| if alternate { other } else { usual });

        let mut platforms = [None; 2];
        if let (Some((first, second)), Some(slots)) = (data.platforms(), subtype.platform_slots()) {
            let show = |present: bool, side: Option<Platform>| {
                let pair = self.platforms.get(side.filter(|_| present)? as usize)?;
                Some(named_or_not(*pair, flags.named))
            };
            platforms = [show(first, slots.platform1), show(second, slots.platform2)];
        }

        let [across_h, across_v, across_other] = self.crossings;
        let crossing = match subtype {
            _ if !data.options().level_crossing => None,
            Subtype::Straight(straight) => Some(match straight.as_str() {
                "STRAIGHTH" => across_h,
                "STRAIGHTV" => across_v,
                _ => across_other,
            }),
            _ => None,
        };

        TrackArt {
            base,
            platforms,
            bridge: base.filter(|_| matches!(data, TrackData::BridgeUnderpass { .. })),
            crossing,
        }
    }

    /// What a piece about to be placed looks like: its art as the palette shows it.
    pub fn ghost(&self, piece: Piece) -> Option<ArtId> {
        match piece {
            Piece::Track(subtype, aspect) => {
                let options = TrackDataOptions {
                    aspect: aspect.value(),
                    ..TrackDataOptions::default()
                };
                let data = TrackData::with_options(subtype, options);
                let flags = PieceFlags {
                    named: true,
                    linked: true,
                };
                self.track(&data, flags).base
            }
            Piece::NamedLocation => Some(self.named_location(true)),
            Piece::Concourse => Some(self.concourse(true)),
            Piece::Parapet(parapet) => self.parapet(parapet),
            Piece::Platform(side) => {
                let pair = self.platforms.get(side as usize)?;
                Some(named_or_not(*pair, true))
            }
            Piece::LevelCrossing => {
                let [_, _, icon] = self.crossings;
                Some(icon)
            }
        }
    }

    pub fn named_location(&self, named: bool) -> ArtId {
        named_or_not(self.locations, named)
    }

    pub fn concourse(&self, named: bool) -> ArtId {
        named_or_not(self.concourses, named)
    }

    pub fn parapet(&self, parapet: ParapetType) -> Option<ArtId> {
        self.parapets.get(parapet as usize).copied()
    }
}

fn named_or_not([unnamed, named]: [ArtId; 2], is_named: bool) -> ArtId {
    if is_named { named } else { unnamed }
}

/// Where a subtype comes in its kind's list.
fn ordinal(subtype: Subtype) -> usize {
    match subtype {
        Subtype::Straight(s) => s as usize,
        Subtype::Directed(s) => s as usize,
        Subtype::Curved(s) => s as usize,
        Subtype::Linked(s) => s as usize,
        Subtype::Exit(s) => s as usize,
        Subtype::Buffer(s) => s as usize,
        Subtype::Signal(s) => s as usize,
        Subtype::BridgeUnderpass(s) => s as usize,
        Subtype::Switch(s) => s as usize,
        Subtype::Crossover(s) => s as usize,
        Subtype::Flyover(s) => s as usize,
    }
}

#[cfg(test)]
mod tests;
