//! RailOS track piece tags mapped by their link tables, never by name.

use crate::track::{Subtype, TrackKind};

/// why: four RailOS compass codes per SpeedTag; -1 marks an unused slot.
pub(super) type LinkRow = [i8; 4];

const EMPTY: LinkRow = [-1, -1, -1, -1];

/// why: compass codes from RailOS TFixedTrackArray, 1 NW through 9 SE, with 5 unused.
#[rustfmt::skip]
const LINKS: [LinkRow; 147] = [
    EMPTY,
    [4, 6, -1, -1], [2, 8, -1, -1], [6, 8, -1, -1], [4, 8, -1, -1], [2, 6, -1, -1], [2, 4, -1, -1],
    [4, 6, 4, 2], [6, 4, 6, 2], [4, 6, 4, 8], [6, 4, 6, 8], [8, 2, 8, 4], [8, 2, 8, 6], [2, 8, 2, 4], [2, 8, 2, 6],
    [4, 6, 2, 8], [1, 9, 3, 7],
    EMPTY,
    [3, 7, -1, -1], [1, 9, -1, -1], [7, 6, -1, -1], [4, 9, -1, -1], [1, 6, -1, -1], [4, 3, -1, -1], [3, 8, -1, -1], [1, 8, -1, -1], [2, 9, -1, -1], [2, 7, -1, -1],
    [4, 6, 4, 3], [6, 4, 6, 1], [4, 6, 4, 9], [6, 4, 6, 7], [8, 2, 8, 1], [8, 2, 8, 3], [2, 8, 2, 7], [2, 8, 2, 9],
    [9, 1, 9, 2], [7, 3, 7, 2], [3, 7, 3, 8], [1, 9, 1, 8], [9, 1, 9, 4], [7, 3, 7, 6], [3, 7, 3, 4], [1, 9, 1, 6],
    [1, 9, 2, 8], [2, 8, 3, 7], [4, 6, 3, 7], [1, 9, 4, 6],
    [2, 8, 4, 6], [4, 6, 2, 8], [3, 7, 1, 9], [1, 9, 3, 7], [2, 8, 1, 9], [2, 8, 3, 7], [3, 7, 2, 8], [1, 9, 2, 8], [4, 6, 3, 7], [4, 6, 1, 9], [1, 9, 4, 6], [3, 7, 4, 6],
    [4, 6, -1, -1], [6, 4, -1, -1], [8, 2, -1, -1], [2, 8, -1, -1], [1, 9, -1, -1], [3, 7, -1, -1], [7, 3, -1, -1], [9, 1, -1, -1],
    [4, 6, -1, -1], [4, 6, -1, -1], [2, 8, -1, -1], [2, 8, -1, -1], [1, 9, -1, -1], [3, 7, -1, -1], [3, 7, -1, -1], [1, 9, -1, -1],
    EMPTY, EMPTY, EMPTY, EMPTY,
    [4, 6, -1, -1], [6, 4, -1, -1], [8, 2, -1, -1], [2, 8, -1, -1], [1, 9, -1, -1], [3, 7, -1, -1], [7, 3, -1, -1], [9, 1, -1, -1],
    [4, 6, -1, -1], [6, 4, -1, -1], [8, 2, -1, -1], [2, 8, -1, -1], [1, 9, -1, -1], [3, 7, -1, -1], [7, 3, -1, -1], [9, 1, -1, -1],
    EMPTY,
    EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
    EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
    EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
    EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY, EMPTY,
    [4, 6, -1, -1], [4, 6, -1, -1], [2, 8, -1, -1], [2, 8, -1, -1],
    [4, 6, -1, -1], [2, 8, -1, -1],
    EMPTY,
    [8, 1, 8, 3], [4, 3, 4, 9], [2, 9, 2, 7], [6, 7, 6, 1], [9, 4, 9, 2], [7, 2, 7, 6], [1, 6, 1, 8], [3, 8, 3, 4],
    [3, 7, -1, -1], [3, 7, -1, -1], [1, 9, -1, -1], [1, 9, -1, -1],
    EMPTY,
    [4, 6, -1, -1], [2, 8, -1, -1],
];

/// Returns the link row for a tag inside the RailOS table.
pub(super) fn links_of_tag(tag: i64) -> Option<LinkRow> {
    let idx = usize::try_from(tag).ok()?;
    LINKS.get(idx).copied()
}

/// why: which of a signal's two links is the exit it protects; the other is the approach.
pub(super) fn signal_end(tag: i64) -> Option<usize> {
    match tag {
        68 | 71 | 74 | 75 => Some(1),
        69 | 70 | 72 | 73 => Some(0),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Piece {
    Simple,
    Points,
    Crossover,
    Bridge,
    Buffers,
    Signal,
    Platform,
    Continuation,
    Gap,
    Concourse,
    Parapet,
    Arrow,
    Footbridge,
    Named,
    LevelCrossing,
    Unused,
}

const PIECE_RANGES: &[(i64, i64, Piece)] = &[
    (1, 6, Piece::Simple),
    (7, 14, Piece::Points),
    (15, 16, Piece::Crossover),
    (18, 27, Piece::Simple),
    (28, 43, Piece::Points),
    (44, 47, Piece::Crossover),
    (48, 59, Piece::Bridge),
    (60, 67, Piece::Buffers),
    (68, 75, Piece::Signal),
    (76, 79, Piece::Platform),
    (80, 87, Piece::Continuation),
    (88, 95, Piece::Gap),
    (96, 96, Piece::Concourse),
    (97, 124, Piece::Parapet),
    (125, 128, Piece::Arrow),
    (129, 130, Piece::Footbridge),
    (131, 131, Piece::Named),
    (132, 139, Piece::Points),
    (140, 143, Piece::Arrow),
    (144, 144, Piece::LevelCrossing),
    (145, 146, Piece::Footbridge),
];

pub(super) fn piece_of(tag: i64) -> Piece {
    PIECE_RANGES
        .iter()
        .find(|&&(lo, hi, _)| tag >= lo && tag <= hi)
        .map_or(Piece::Unused, |&(_, _, piece)| piece)
}

const COMPASS_OFFSETS: [(i32, i32); 10] = [
    (0, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (0, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// why: RailOS compass codes count screen y downward; our link index counts +Y up.
pub(super) fn link_of(compass: i64) -> Option<u8> {
    let idx = usize::try_from(compass).ok()?;
    let &(dx, dy_screen) = COMPASS_OFFSETS.get(idx)?;
    let dy = -dy_screen;
    u8::try_from((1 - dy) * 3 + (dx + 1)).ok()
}

pub(super) fn links_of(tag: i64) -> Vec<u8> {
    let Some(row) = links_of_tag(tag) else {
        return Vec::new();
    };
    row.into_iter()
        .filter(|&l| l > 0)
        .filter_map(|l| link_of(i64::from(l)))
        .collect()
}

fn same_set(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

pub(super) fn pair_key(a: u8, b: u8) -> (u8, u8) {
    if a < b { (a, b) } else { (b, a) }
}

pub(super) fn subtype_by_links(kind: TrackKind, links: &[u8]) -> Option<Subtype> {
    Subtype::of_kind(kind)
        .into_iter()
        .find(|subtype| same_set(subtype.links(), links))
}

/// why: two flyovers share each set of links and differ in which track is on top. RailOS lists the top one first.
pub(super) fn flyover_subtype(tag: i64) -> Option<Subtype> {
    let [a, b, _, _] = links_of_tag(tag)?;
    let links = links_of(tag);
    let top = [link_of(i64::from(a))?, link_of(i64::from(b))?];
    Subtype::of_kind(TrackKind::Flyover).into_iter().find(|s| {
        same_set(s.links(), &links) && s.flyover_top_links().is_some_and(|t| same_set(&t, &top))
    })
}

/// why: a switch matches only when both rails are the piece's two paths, not merely the same link set.
pub(super) fn switch_subtype(tag: i64) -> Option<Subtype> {
    let [a, b, c, d] = links_of_tag(tag)?;
    let mut want = [
        pair_key(link_of(i64::from(a))?, link_of(i64::from(b))?),
        pair_key(link_of(i64::from(c))?, link_of(i64::from(d))?),
    ];
    want.sort();
    Subtype::of_kind(TrackKind::Switch).into_iter().find(|s| {
        let mut rails: Vec<(u8, u8)> = s.rails().into_iter().map(|r| pair_key(r.a, r.b)).collect();
        rails.sort();
        rails.len() == 2 && rails.as_slice() == want.as_slice()
    })
}
