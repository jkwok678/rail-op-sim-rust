//! Mirroring and rotating pieces.

use super::data::TrackData;
use super::kind::Subtype;
use super::links::Rail;
use crate::enums::{BridgeUnderpassType, ParapetType, Platform, string_enum};

string_enum! {
    /// why: named as seen on the screen: mirror swaps left and right, flip swaps up and down, right is a clockwise quarter.
    Turn {
        Mirror => "mirror",
        Flip => "flip",
        Right => "right",
        Left => "left",
        Half => "half",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnedTrack {
    pub data: TrackData,
    /// why: which rail is main depends on link numbers, so a turn can make it the secondary one; speeds and lengths must then swap to stay on their rails.
    pub swaps_rails: bool,
}

const LINKS_PER_ROW: u8 = 3;
const LAST: u8 = LINKS_PER_ROW - 1;

/// Where a link goes. A number that is not a link is returned unchanged.
pub fn turn_link(link: u8, turn: Turn) -> u8 {
    if link >= LINKS_PER_ROW * LINKS_PER_ROW {
        return link;
    }
    let (row, col) = (link / LINKS_PER_ROW, link % LINKS_PER_ROW);
    let (row, col) = match turn {
        Turn::Mirror => (row, LAST - col),
        Turn::Flip => (LAST - row, col),
        Turn::Right => (col, LAST - row),
        Turn::Left => (LAST - col, row),
        Turn::Half => (LAST - row, LAST - col),
    };
    row * LINKS_PER_ROW + col
}

fn link_set(links: impl IntoIterator<Item = u8>, turn: Option<Turn>) -> u16 {
    links.into_iter().fold(0, |mask, link| {
        mask | (1 << turn.map_or(link, |t| turn_link(link, t)))
    })
}

fn rail_set(rail: &Rail, turn: Option<Turn>) -> u16 {
    link_set([rail.a, rail.b], turn)
}

/// why: everything that tells a piece from the others of its kind, so two pieces with the same shape are the same piece.
#[derive(PartialEq, Eq)]
struct Shape {
    links: u16,
    rails: Vec<u16>,
    facing: Option<u8>,
    top: u16,
    /// why: a bridge and an underpass share their links, so only this tells them apart.
    underpass: bool,
}

fn shape_of(subtype: Subtype, turn: Option<Turn>) -> Shape {
    let facing = subtype
        .signal_facing_exit()
        .or_else(|| subtype.directed_flow().map(|flow| flow.exit));
    let mut rails: Vec<u16> = subtype.rails().iter().map(|r| rail_set(r, turn)).collect();
    rails.sort();
    Shape {
        links: link_set(subtype.links().iter().copied(), turn),
        rails,
        facing: facing.map(|link| turn.map_or(link, |t| turn_link(link, t))),
        top: link_set(subtype.flyover_top_links().into_iter().flatten(), turn),
        underpass: matches!(
            subtype,
            Subtype::BridgeUnderpass(
                BridgeUnderpassType::Underpass1 | BridgeUnderpassType::Underpass2
            )
        ),
    }
}

fn main_rail(subtype: Subtype, turn: Option<Turn>) -> Option<u16> {
    subtype
        .rails()
        .iter()
        .find(|rail| !rail.secondary)
        .map(|rail| rail_set(rail, turn))
}

fn turned_subtype(from: Subtype, turn: Turn) -> Subtype {
    let wanted = shape_of(from, Some(turn));
    // why: every piece has a turned twin, which the tests check, so the fallback is never taken.
    Subtype::of_kind(from.kind())
        .into_iter()
        .find(|&to| shape_of(to, None) == wanted)
        .unwrap_or(from)
}

fn side_link(side: Platform) -> u8 {
    match side {
        Platform::Up => 1,
        Platform::Left => 3,
        Platform::Right => 5,
        Platform::Down => 7,
    }
}

fn turn_platforms(flags: (bool, bool), from: Subtype, to: Subtype, turn: Turn) -> (bool, bool) {
    // why: a map file can put a platform on a piece with no sides for one; there is nothing to turn, so it stays as it was.
    let (Some(before), Some(after)) = (from.platform_slots(), to.platform_slots()) else {
        return flags;
    };
    let turned = [(flags.0, before.platform1), (flags.1, before.platform2)]
        .map(|(on, side)| side.filter(|_| on).map(|s| turn_link(side_link(s), turn)));
    let is_filled =
        |side: Option<Platform>| side.is_some_and(|s| turned.contains(&Some(side_link(s))));
    (is_filled(after.platform1), is_filled(after.platform2))
}

pub fn turn_track(data: TrackData, turn: Turn) -> TurnedTrack {
    let from = data.subtype();
    let to = turned_subtype(from, turn);
    let swaps_rails = main_rail(from, Some(turn)) != main_rail(to, None);

    let mut options = data.options();
    if let Some(flags) = data.platforms() {
        (options.platform1, options.platform2) = turn_platforms(flags, from, to, turn);
    }
    TurnedTrack {
        data: TrackData::with_options(to, options),
        swaps_rails,
    }
}

// why: a parapet has no links to work from, so this is RailOS's table in our numbering: entry n is the number that parapet n becomes.
const PARAPET_MIRROR: [u8; 28] = [
    2, 1, 4, 3, 11, 7, 6, 9, 8, 16, 5, 13, 12, 15, 14, 10, 18, 17, 19, 20, 22, 21, 24, 23, 28, 26,
    27, 25,
];
const PARAPET_FLIP: [u8; 28] = [
    3, 4, 1, 2, 12, 8, 9, 6, 7, 17, 13, 5, 11, 15, 14, 18, 10, 16, 19, 20, 23, 24, 21, 22, 25, 27,
    26, 28,
];
const PARAPET_RIGHT: [u8; 28] = [
    11, 13, 5, 12, 2, 16, 18, 10, 17, 7, 4, 1, 3, 15, 14, 9, 6, 8, 20, 19, 22, 24, 21, 23, 26, 28,
    25, 27,
];

pub fn turn_parapet(parapet: ParapetType, turn: Turn) -> ParapetType {
    let Some(index) = ParapetType::ALL.iter().position(|&p| p == parapet) else {
        return parapet;
    };
    let read = |table: &[u8; 28]| {
        table
            .get(index)
            .map(|&number| usize::from(number).saturating_sub(1))
    };
    let turned = match turn {
        Turn::Half => return turn_parapet(turn_parapet(parapet, Turn::Mirror), Turn::Flip),
        Turn::Mirror => read(&PARAPET_MIRROR),
        Turn::Flip => read(&PARAPET_FLIP),
        Turn::Right => read(&PARAPET_RIGHT),
        // why: left undoes right, so the table is read backwards.
        Turn::Left => PARAPET_RIGHT
            .iter()
            .position(|&number| usize::from(number) == index + 1),
    };
    // why: every table is a permutation, which the tests check, so the fallback is never taken.
    turned
        .and_then(|i| ParapetType::ALL.get(i))
        .copied()
        .unwrap_or(parapet)
}
