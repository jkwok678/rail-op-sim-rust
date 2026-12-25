//! Conversion of RailOS `.rly` railway files into `RailMap`.
//!
//! why: follows RailOS TTrack::LoadTrack, TTextHandler::LoadText and TOnePrefDir::LoadPrefDir,
//! and builds through the real model so the result matches an editor-built map.

use indexmap::{IndexMap, IndexSet};

use super::characters::is_js_space;
use super::pictures::{RailosImageFile, RlyPicture, place_railos_pictures};
use super::pieces::{
    Piece, flyover_subtype, link_of, links_of, links_of_tag, pair_key, piece_of, signal_end,
    subtype_by_links, switch_subtype,
};
use crate::elements::{Font, Text};
use crate::enums::{BridgeUnderpassType, ParapetType, Platform};
use crate::map::{HomeView, NamedRef, RailMap, TextId, TrackId};
use crate::timetable::{Cell, cell_to_location};
use crate::track::{Rail, SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind};

const MAX_SAFE_INT: i64 = 9_007_199_254_740_991;

/// why: the editor uses one element coordinate per cell.
const APP_IMAGE_SIZE: f64 = 1.0;
/// why: RailOS free-standing labels are in pixels, 16 per cell.
const RAILOS_CELL_PIXELS: f64 = 16.0;

const FIRST_PARAPET_TAG: i64 = 97;

/// why: RailOS parapet tags do not map to PARAPET(tag - 96); the two sets order their blocks of five differently.
#[rustfmt::skip]
const PARAPET_TYPE: [ParapetType; 28] = [
    ParapetType::Parapet1,
    ParapetType::Parapet2,
    ParapetType::Parapet3,
    ParapetType::Parapet4,
    ParapetType::Parapet5,
    ParapetType::Parapet11,
    ParapetType::Parapet12,
    ParapetType::Parapet13,
    ParapetType::Parapet14,
    ParapetType::Parapet15,
    ParapetType::Parapet21,
    ParapetType::Parapet22,
    ParapetType::Parapet23,
    ParapetType::Parapet24,
    ParapetType::Parapet6,
    ParapetType::Parapet7,
    ParapetType::Parapet8,
    ParapetType::Parapet9,
    ParapetType::Parapet10,
    ParapetType::Parapet16,
    ParapetType::Parapet17,
    ParapetType::Parapet18,
    ParapetType::Parapet19,
    ParapetType::Parapet20,
    ParapetType::Parapet25,
    ParapetType::Parapet26,
    ParapetType::Parapet27,
    ParapetType::Parapet28,
];

/// why: the bits of a Windows TFontStyles set, as RailOS writes it.
const STYLE_BOLD: i64 = 1;
const STYLE_ITALIC: i64 = 2;
const STYLE_UNDERLINE: i64 = 4;
const STYLE_STRIKETHROUGH: i64 = 8;

const BLACK: i64 = 0x000000;
const WHITE: i64 = 0xffffff;

/// why: RailOS saves only the top left cell of its home view, so the size is what it shows on a 1920 x 1080 screen.
const RAILOS_SCREEN_COLUMNS: f64 = 116.0;
const RAILOS_SCREEN_ROWS: f64 = 55.0;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiveElement {
    tv: i64,
    tag: i64,
    h: i64,
    v: i64,
    partner: Option<i64>,
    lengths: [i64; 2],
    speeds: [i64; 2],
    location_name: String,
    active_name: String,
    marker: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InactiveElement {
    tag: i64,
    h: i64,
    v: i64,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RlyText {
    x: i64,
    y: i64,
    text: String,
    font: String,
    size: i64,
    colour: i64,
    style: i64,
}

/// why: compass codes stay raw until build, so a code with no direction is a warning there instead of a parse failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RlyPrefDir {
    tv: i64,
    entry_compass: i64,
    exit_compass: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rly {
    active: Vec<ActiveElement>,
    inactive: Vec<InactiveElement>,
    texts: Vec<RlyText>,
    pref_dirs: Vec<RlyPrefDir>,
    home: [i64; 2],
    pictures: Vec<RlyPicture>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailosRailwayCounts {
    pub track_elements: usize,
    pub other_elements: usize,
    pub labels: usize,
}

#[derive(Debug, Clone)]
pub struct RailosRailwayResult {
    /// why: one element coordinate per cell, the editor's scale, not RailOS pixels.
    pub map: RailMap,
    pub warnings: Vec<String>,
    pub counts: RailosRailwayCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidRailosFileError(pub String);

struct Lines<'a> {
    lines: Vec<&'a str>,
    i: usize,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            lines: text.split('\n').collect(),
            i: 0,
        }
    }

    fn str_line(&mut self) -> String {
        let raw = self.lines.get(self.i).copied().unwrap_or("");
        self.i += 1;
        let stripped: String = raw.chars().filter(|&c| c != '\r' && c != '\0').collect();
        stripped.trim_end_matches(is_js_space).to_owned()
    }

    /// why: RailOS writes plain integers; parseInt would read "1e3" as 1 and silently change the value.
    fn int(&mut self) -> Result<i64, InvalidRailosFileError> {
        let s = self.str_line();
        let trimmed = s.trim_matches(is_js_space);
        let digits = trimmed.strip_prefix('-').unwrap_or(trimmed);
        let valid = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        let parsed = if valid {
            trimmed
                .parse::<i64>()
                .ok()
                .filter(|&n| (-MAX_SAFE_INT..=MAX_SAFE_INT).contains(&n))
        } else {
            None
        };
        parsed.ok_or_else(|| {
            InvalidRailosFileError(format!(
                "Not a RailOS railway: line {} should be a number, not \"{trimmed}\".",
                self.i
            ))
        })
    }

    fn bool_val(&mut self) -> Result<bool, InvalidRailosFileError> {
        self.int().map(|n| n != 0)
    }

    fn skip_ints(&mut self, count: usize) -> Result<(), InvalidRailosFileError> {
        for _ in 0..count {
            self.int()?;
        }
        Ok(())
    }

    fn skip_strs(&mut self, count: usize) {
        for _ in 0..count {
            self.str_line();
        }
    }

    fn skip_bools(&mut self, count: usize) -> Result<(), InvalidRailosFileError> {
        for _ in 0..count {
            self.bool_val()?;
        }
        Ok(())
    }
}

fn read_active(lines: &mut Lines<'_>) -> Result<ActiveElement, InvalidRailosFileError> {
    let tv = lines.int()?;
    let tag = lines.int()?;
    let h = lines.int()?;
    let v = lines.int()?;
    let mut partner = None;
    let piece = piece_of(tag);
    if piece == Piece::Gap {
        lines.skip_ints(1)?; // ConnLinkPos
        partner = Some(lines.int()?);
    }
    if piece == Piece::Signal || piece == Piece::Points {
        lines.skip_ints(1)?; // attribute
    }
    if piece == Piece::Signal {
        lines.skip_ints(1)?; // calling-on
    }
    let lengths = [lines.int()?, lines.int()?];
    let speeds = [lines.int()?, lines.int()?];
    let location_name = lines.str_line();
    let active_name = lines.str_line();
    let marker = lines.str_line();
    Ok(ActiveElement {
        tv,
        tag,
        h,
        v,
        partner,
        lengths,
        speeds,
        location_name,
        active_name,
        marker,
    })
}

fn read_rly(text: &str) -> Result<Rly, InvalidRailosFileError> {
    let mut lines = Lines::new(text);
    lines.skip_strs(1); // version
    let home = [lines.int()?, lines.int()?];
    let mut active = Vec::new();
    let n_active = lines.int()?;
    // why: RailOS adds a 1 to this marker when a list of pictures follows everything else.
    let has_graphics = lines.str_line() == "**Active elements**1";
    for _ in 0..n_active {
        active.push(read_active(&mut lines)?);
    }
    let mut inactive = Vec::new();
    let n_inactive = lines.int()?;
    lines.skip_strs(1); // **Inactive elements**
    for _ in 0..n_inactive {
        lines.int()?;
        let tag = lines.int()?;
        let h = lines.int()?;
        let v = lines.int()?;
        let name = lines.str_line();
        lines.skip_strs(1); // marker
        inactive.push(InactiveElement { tag, h, v, name });
    }
    let mut texts = Vec::new();
    let n_texts = lines.int()?;
    for _ in 0..n_texts {
        let x = lines.int()?;
        let y = lines.int()?;
        let text = lines.str_line();
        let font = lines.str_line();
        let size = lines.int()?;
        let colour = lines.int()?;
        lines.skip_ints(1)?; // charset
        let style = lines.int()?;
        texts.push(RlyText {
            x,
            y,
            text,
            font,
            size,
            colour,
            style,
        });
    }
    let mut pref_dirs = Vec::new();
    let n_pref = lines.int()?;
    for _ in 0..n_pref {
        lines.skip_ints(1)?; // position in PrefDirVector
        let tv = lines.int()?;
        let e_link = lines.int()?;
        lines.skip_ints(1)?; // ELinkPos
        let x_link = lines.int()?;
        lines.skip_ints(3)?; // XLinkPos, EXNumber, CheckCount
        lines.skip_bools(3)?; // IsARoute, AutoSignals, PrefDirRoute
        lines.skip_strs(1); // marker
        pref_dirs.push(RlyPrefDir {
            tv,
            entry_compass: e_link,
            exit_compass: x_link,
        });
    }
    let mut pictures = Vec::new();
    let n_pictures = if has_graphics { lines.int()? } else { 0 };
    for _ in 0..n_pictures {
        pictures.push(RlyPicture {
            file: lines.str_line(),
            h: lines.int()?,
            v: lines.int()?,
        });
    }
    Ok(Rly {
        active,
        inactive,
        texts,
        pref_dirs,
        home,
        pictures,
    })
}

/// why: RailOS (H, V) counts screen y downward; our cell counts +Y up.
pub fn railos_cell(h: i32, v: i32) -> Cell {
    Cell {
        gx: h,
        gy: v.saturating_neg(),
    }
}

fn checked_railos_cell(h: i64, v: i64) -> Result<Cell, InvalidRailosFileError> {
    let gx = i32::try_from(h).ok();
    let gy = v.checked_neg().and_then(|neg| i32::try_from(neg).ok());
    match (gx, gy) {
        (Some(gx), Some(gy)) => Ok(Cell { gx, gy }),
        _ => Err(InvalidRailosFileError(format!(
            "Not a RailOS railway: coordinate ({h}, {v}) is out of range."
        ))),
    }
}

fn where_label(h: i64, v: i64) -> String {
    format!("RailOS ({h}, {v})")
}

/// why: a compass code outside 1-9 (or the unused 5) has no direction, so the caller can warn instead of throwing.
fn compass_link(compass: i64) -> Option<u8> {
    if (1..=9).contains(&compass) && compass != 5 {
        link_of(compass)
    } else {
        None
    }
}

fn platform_side(tag: i64) -> Option<Platform> {
    match tag {
        76 => Some(Platform::Up),
        77 => Some(Platform::Down),
        78 => Some(Platform::Left),
        79 => Some(Platform::Right),
        _ => None,
    }
}

/// why: one imported track and the RailOS element it came from, so a later warning can name the element's cell.
struct Placed<'a> {
    track: TrackId,
    el: &'a ActiveElement,
}

/// why: one conversion run, so warnings cannot leak from one file into the next.
struct RailwayBuilder<'a> {
    rly: &'a Rly,
    warnings: Vec<String>,
    map: RailMap,
    active_tvs: IndexSet<i64>,
}

impl<'a> RailwayBuilder<'a> {
    fn new(rly: &'a Rly) -> Self {
        let mut map = RailMap::new();
        map.set_image_size(APP_IMAGE_SIZE);
        let active_tvs = rly.active.iter().map(|el| el.tv).collect();
        Self {
            rly,
            warnings: Vec::new(),
            map,
            active_tvs,
        }
    }

    fn build(mut self) -> Result<(RailMap, Vec<String>), InvalidRailosFileError> {
        let mut by_tv: IndexMap<i64, Placed<'a>> = IndexMap::new();
        let mut first_error: Option<InvalidRailosFileError> = None;

        // Avoid borrowing `self` twice by keeping closure operations local.
        let rly = self.rly;
        let active_tvs = self.active_tvs.clone();
        let mut warnings = std::mem::take(&mut self.warnings);

        self.map.deferring_revalidation(|map| {
            let mut by_cell: IndexMap<(i64, i64), &'a ActiveElement> = IndexMap::new();
            for el in &rly.active {
                match place_active(map, rly, el, &mut by_cell, &mut warnings) {
                    Ok(Some(placed)) => {
                        by_tv.insert(el.tv, placed);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        first_error = Some(err);
                        return;
                    }
                }
            }
            pair_gaps(map, &by_tv, &mut warnings);
            for p in &rly.pref_dirs {
                apply_pref_dir(map, *p, &by_tv, &active_tvs, &mut warnings);
            }
        });

        self.warnings = warnings;
        if let Some(err) = first_error {
            return Err(err);
        }

        self.place_inactive()?;
        self.name_everything()?;
        Ok((self.map, self.warnings))
    }

    fn place_platform(&mut self, el: &InactiveElement, x: i32, y: i32) {
        let side = platform_side(el.tag);
        let before = self
            .map
            .track_at(x, y)
            .map(|t| (t.platform1(), t.platform2()));
        if let Some(side) = side {
            self.map.add_platform(side, x, y);
        }
        let after = self
            .map
            .track_at(x, y)
            .map(|t| (t.platform1(), t.platform2()));
        if before.is_none() || after == before {
            self.warnings.push(format!(
                "{}: platform could not be added to the track there; skipped.",
                where_label(el.h, el.v)
            ));
        }
    }

    fn place_parapet(&mut self, el: &InactiveElement, x: i32, y: i32) {
        let index = el.tag.checked_sub(FIRST_PARAPET_TAG);
        let parapet = index
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| PARAPET_TYPE.get(i).copied());
        let Some(parapet) = parapet else {
            self.warnings.push(format!(
                "{}: no equivalent for RailOS parapet {}; skipped.",
                where_label(el.h, el.v),
                el.tag
            ));
            return;
        };
        self.map.add_parapet(parapet, x, y);
    }

    fn place_level_crossing(&mut self, el: &InactiveElement, x: i32, y: i32) {
        self.map.add_level_crossing(x, y);
        if !self
            .map
            .track_at(x, y)
            .is_some_and(|t| t.has_level_crossing())
        {
            self.warnings.push(format!(
                "{}: level crossing needs plain straight track with nothing else on it; skipped.",
                where_label(el.h, el.v)
            ));
        }
    }

    /// why: concourses and parapets fill a whole cell, so anything already there blocks them.
    fn place_alone(&mut self, el: &InactiveElement, x: i32, y: i32, place: impl FnOnce(&mut Self)) {
        if self.map.has_element_at(x, y) {
            self.warnings.push(format!(
                "{}: RailOS piece {} needs an empty cell; skipped.",
                where_label(el.h, el.v),
                el.tag
            ));
            return;
        }
        place(self);
    }

    fn place_one_inactive(&mut self, el: &InactiveElement, x: i32, y: i32) {
        match piece_of(el.tag) {
            Piece::Platform => self.place_platform(el, x, y),
            Piece::Concourse => {
                self.place_alone(el, x, y, |builder| {
                    builder.map.create_add_concourse(x, y);
                });
            }
            Piece::Parapet => {
                self.place_alone(el, x, y, |builder| {
                    builder.place_parapet(el, x, y);
                });
            }
            Piece::Named => {
                self.map.create_add_named_location(x, y);
                if self.map.named_location_at(x, y).is_none() {
                    self.warnings.push(format!(
                        "{}: named location could not be placed there; skipped.",
                        where_label(el.h, el.v)
                    ));
                }
            }
            Piece::LevelCrossing => self.place_level_crossing(el, x, y),
            _ => {
                self.warnings.push(format!(
                    "{}: no equivalent for RailOS inactive piece {}; skipped.",
                    where_label(el.h, el.v),
                    el.tag
                ));
            }
        }
    }

    /// why: RailOS ignores an exact repeat of an inactive piece on its cell, so the import does too, silently.
    fn place_inactive(&mut self) -> Result<(), InvalidRailosFileError> {
        let mut seen: IndexSet<(i64, i64, i64)> = IndexSet::new();
        for el in &self.rly.inactive {
            if !seen.insert((el.h, el.v, el.tag)) {
                continue;
            }
            let cell = checked_railos_cell(el.h, el.v)?;
            let Some((x, y)) = cell_to_location(&self.map, cell) else {
                return Err(InvalidRailosFileError(format!(
                    "Not a RailOS railway: coordinate ({}, {}) is out of range.",
                    el.h, el.v
                )));
            };
            self.place_one_inactive(el, x, y);
        }
        Ok(())
    }

    /// why: one Text is shared by every element with that location name, and a free RailOS label with the same words keeps its position.
    fn name_everything(&mut self) -> Result<(), InvalidRailosFileError> {
        let mut free_texts: IndexMap<&str, (usize, &RlyText)> = IndexMap::new();
        for (idx, t) in self.rly.texts.iter().enumerate() {
            free_texts.entry(t.text.as_str()).or_insert((idx, t));
        }
        let mut texts: IndexMap<String, TextId> = IndexMap::new();
        let mut used: IndexSet<usize> = IndexSet::new();

        let text_for = |map: &mut RailMap,
                        texts: &mut IndexMap<String, TextId>,
                        used: &mut IndexSet<usize>,
                        name: &str,
                        fallback: Cell|
         -> TextId {
            if let Some(&existing) = texts.get(name) {
                return existing;
            }
            let text = if let Some(&(idx, free)) = free_texts.get(name) {
                used.insert(idx);
                free_text(free)
            } else {
                Text::new(
                    f64::from(fallback.gx),
                    f64::from(fallback.gy),
                    name,
                    Font::new("sans-serif", 10.0),
                )
            };
            let id = map.add_text(text);
            texts.insert(name.to_owned(), id);
            id
        };

        // Inactive names first (matches TS order).
        for el in &self.rly.inactive {
            let piece = piece_of(el.tag);
            if el.name.is_empty() || (piece != Piece::Named && piece != Piece::Concourse) {
                continue;
            }
            let cell = checked_railos_cell(el.h, el.v)?;
            let target = if piece == Piece::Named {
                self.map
                    .named_location_at(cell.gx, cell.gy)
                    .map(NamedRef::NamedLocation)
            } else {
                self.map.named_element_at(cell.gx, cell.gy)
            };
            if let Some(target) = target {
                let text_id = text_for(&mut self.map, &mut texts, &mut used, &el.name, cell);
                self.map.set_name(target, Some(text_id));
            }
        }

        // Active names next.
        for el in &self.rly.active {
            let cell = checked_railos_cell(el.h, el.v)?;
            let Some(track_id) = self.map.track_id_at(cell.gx, cell.gy) else {
                continue;
            };
            let Some(track) = self.map.track(track_id) else {
                continue;
            };
            let bridge = track.kind() == TrackKind::BridgeUnderpass;
            let has_linked_named = self.map.riding_location(track_id).is_some();
            if !track.has_platform() && !has_linked_named && !bridge {
                continue;
            }
            let fallback_name;
            let name = if !el.active_name.is_empty() {
                el.active_name.as_str()
            } else if !el.location_name.is_empty() {
                el.location_name.as_str()
            } else if bridge {
                fallback_name = format!("Footbridge ({}, {})", cell.gx, cell.gy);
                fallback_name.as_str()
            } else {
                ""
            };
            if !name.is_empty() {
                let text_id = text_for(&mut self.map, &mut texts, &mut used, name, cell);
                self.map.set_name(NamedRef::Track(track_id), Some(text_id));
            }
        }

        // why: a label that matched no location name is free-standing and still has to be placed.
        for (idx, t) in self.rly.texts.iter().enumerate() {
            if !used.contains(&idx) {
                self.map.add_text(free_text(t));
            }
        }
        Ok(())
    }
}

/// why: RailOS keeps one active element per cell and silently ignores an exact repeat, so a repeat is a no-op and any other clash is reported.
fn place_active<'a>(
    map: &mut RailMap,
    rly: &Rly,
    el: &'a ActiveElement,
    by_cell: &mut IndexMap<(i64, i64), &'a ActiveElement>,
    warnings: &mut Vec<String>,
) -> Result<Option<Placed<'a>>, InvalidRailosFileError> {
    let cell = checked_railos_cell(el.h, el.v)?;
    let Some((x, y)) = cell_to_location(map, cell) else {
        return Err(InvalidRailosFileError(format!(
            "Not a RailOS railway: coordinate ({}, {}) is out of range.",
            el.h, el.v
        )));
    };
    if let Some(&first) = by_cell.get(&(el.h, el.v)) {
        let track = map.track_id_at(x, y);
        if first.tag == el.tag
            && let Some(track) = track
        {
            return Ok(Some(Placed { track, el: first }));
        }
        warnings.push(format!(
            "{}: RailOS piece {} is on the same cell as piece {}; skipped.",
            where_label(el.h, el.v),
            el.tag,
            first.tag
        ));
        return Ok(None);
    }
    let Some(data) = track_data_for(rly, el, warnings) else {
        warnings.push(format!(
            "{}: no equivalent for RailOS piece {}; skipped.",
            where_label(el.h, el.v),
            el.tag
        ));
        return Ok(None);
    };
    let Ok(track) = map.add_track(data, x, y) else {
        warnings.push(format!(
            "{}: RailOS piece {} could not be placed; skipped.",
            where_label(el.h, el.v),
            el.tag
        ));
        return Ok(None);
    };
    apply_figures(map, track, el);
    by_cell.insert((el.h, el.v), el);
    Ok(Some(Placed { track, el }))
}

fn apply_pref_dir(
    map: &mut RailMap,
    p: RlyPrefDir,
    by_tv: &IndexMap<i64, Placed<'_>>,
    active_tvs: &IndexSet<i64>,
    warnings: &mut Vec<String>,
) {
    let Some(placed) = by_tv.get(&p.tv) else {
        // why: a preferred direction on a track that was skipped is already covered by that track's warning.
        if !active_tvs.contains(&p.tv) {
            warnings.push(format!(
                "preferred direction names RailOS track {}, which is not in the file; dropped.",
                p.tv
            ));
        }
        return;
    };
    let el = placed.el;
    let (Some(entry), Some(exit)) = (compass_link(p.entry_compass), compass_link(p.exit_compass))
    else {
        warnings.push(format!(
            "{}: preferred direction uses unknown compass codes {}→{}; dropped.",
            where_label(el.h, el.v),
            p.entry_compass,
            p.exit_compass
        ));
        return;
    };
    if !map.add_preferred_direction(placed.track, entry, exit) {
        warnings.push(format!(
            "{}: preferred direction {entry}→{exit} not valid here; dropped.",
            where_label(el.h, el.v)
        ));
    }
}

/// why: a gap's partner is the element its Conn[0] names, and both mouths must be connected.
fn pair_gaps(map: &mut RailMap, by_tv: &IndexMap<i64, Placed<'_>>, warnings: &mut Vec<String>) {
    let mut paired: IndexSet<TrackId> = IndexSet::new();
    for placed in by_tv.values() {
        let Some(partner_tv) = placed.el.partner else {
            continue;
        };
        if paired.contains(&placed.track) {
            continue;
        }
        let other = by_tv.get(&partner_tv).map(|p| p.track);
        let valid = other.is_some_and(|other_id| {
            other_id != placed.track
                && !paired.contains(&other_id)
                && map
                    .track(placed.track)
                    .is_some_and(|t| t.kind() == TrackKind::Linked)
                && map
                    .track(other_id)
                    .is_some_and(|t| t.kind() == TrackKind::Linked)
        });
        let Some(other_id) = other.filter(|_| valid) else {
            warnings.push(format!(
                "{}: gap names RailOS track {partner_tv} as its partner, which is not a free gap; left unconnected.",
                where_label(placed.el.h, placed.el.v)
            ));
            continue;
        };
        map.connect_linked_tracks(placed.track, other_id);
        paired.insert(placed.track);
        paired.insert(other_id);
    }
}

fn by_links(kind: TrackKind, links: &[u8]) -> Option<TrackData> {
    subtype_by_links(kind, links).map(TrackData::new)
}

fn track_data_for(rly: &Rly, el: &ActiveElement, warnings: &mut Vec<String>) -> Option<TrackData> {
    let piece = piece_of(el.tag);
    let links = links_of(el.tag);
    match piece {
        Piece::Simple => {
            by_links(TrackKind::Straight, &links).or_else(|| by_links(TrackKind::Curved, &links))
        }
        Piece::Points => switch_subtype(el.tag).map(TrackData::new),
        Piece::Crossover => by_links(TrackKind::Crossover, &links),
        Piece::Bridge => flyover_subtype(el.tag).map(TrackData::new),
        Piece::Buffers => links
            .get(1..2)
            .and_then(|slice| by_links(TrackKind::Buffer, slice)),
        Piece::Continuation => links
            .get(1..2)
            .and_then(|slice| by_links(TrackKind::Exit, slice)),
        Piece::Gap => links
            .get(1..2)
            .and_then(|slice| by_links(TrackKind::Linked, slice)),
        Piece::Signal => {
            let end = signal_end(el.tag)?;
            let exit = links.get(end).copied()?;
            let subtype = Subtype::of_kind(TrackKind::Signal)
                .into_iter()
                .find(|s| s.signal_facing_exit() == Some(exit))?;
            Some(TrackData::with_options(
                subtype,
                TrackDataOptions {
                    aspect: signal_aspect(&el.marker),
                    ..TrackDataOptions::default()
                },
            ))
        }
        Piece::Footbridge => {
            let over = el.tag == 129 || el.tag == 130;
            let vertical = el.tag == 130 || el.tag == 146;
            let bt = match (over, vertical) {
                (true, false) => BridgeUnderpassType::Bridge1,
                (true, true) => BridgeUnderpassType::Bridge2,
                (false, false) => BridgeUnderpassType::Underpass1,
                (false, true) => BridgeUnderpassType::Underpass2,
            };
            Some(TrackData::new(Subtype::BridgeUnderpass(bt)))
        }
        Piece::Arrow => arrow_data(rly, el, &links, warnings),
        _ => None,
    }
}

/// why: a one-way arrow with a single preferred direction becomes directed track; any other count falls back to straight.
fn arrow_data(
    rly: &Rly,
    el: &ActiveElement,
    links: &[u8],
    warnings: &mut Vec<String>,
) -> Option<TrackData> {
    let pairs: Vec<RlyPrefDir> = rly
        .pref_dirs
        .iter()
        .copied()
        .filter(|p| p.tv == el.tv)
        .collect();
    let (entry, exit) = if let [one] = pairs.as_slice() {
        (
            compass_link(one.entry_compass),
            compass_link(one.exit_compass),
        )
    } else {
        (None, None)
    };
    let directed = Subtype::of_kind(TrackKind::Directed).into_iter().find(|s| {
        s.directed_flow()
            .is_some_and(|flow| Some(flow.entry) == entry && Some(flow.exit) == exit)
    });
    if let Some(directed) = directed {
        return Some(TrackData::new(directed));
    }
    warnings.push(format!(
        "{}: one-way arrow has {} preferred directions; imported as two-way straight track.",
        where_label(el.h, el.v),
        pairs.len()
    ));
    by_links(TrackKind::Straight, links)
}

/// why: RailOS writes a Windows colour, whose bytes run blue, green, red. Black and white are what it
/// uses for ordinary text on a light or a dark background, and a value out of range names a system
/// colour, so those keep the theme's own text colour.
fn text_color(colour: i64) -> Option<String> {
    if colour <= BLACK || colour >= WHITE {
        return None;
    }
    let r = colour & 0xff;
    let g = (colour >> 8) & 0xff;
    let b = (colour >> 16) & 0xff;
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

fn free_text(t: &RlyText) -> Text {
    let has = |bit: i64| (t.style & bit) != 0;
    let mut font = Font::new(&t.font, t.size as f64);
    if has(STYLE_BOLD) {
        font.bold = Some(true);
    }
    if has(STYLE_ITALIC) {
        font.italic = Some(true);
    }
    if has(STYLE_UNDERLINE) {
        font.underline = Some(true);
    }
    if has(STYLE_STRIKETHROUGH) {
        font.strikethrough = Some(true);
    }
    font.color = text_color(t.colour);
    let x = t.x as f64 / RAILOS_CELL_PIXELS;
    let y = if t.y == 0 {
        0.0
    } else {
        -(t.y as f64) / RAILOS_CELL_PIXELS
    };
    Text::new(x, y, &t.text, font)
}

fn signal_aspect(marker: &str) -> i32 {
    match marker.chars().next() {
        Some('3') => SignalAspect::ThreeAspect.value(),
        Some('2') => SignalAspect::TwoAspect.value(),
        Some('G') => SignalAspect::Shunt.value(),
        _ => SignalAspect::FourAspect.value(),
    }
}

/// why: RailOS stores its first link pair as path 0, which is our secondary path when that pair is the diverging rail.
fn main_rail_of(rails: &[Rail], tag: i64) -> usize {
    let Some([a, b, _, _]) = links_of_tag(tag) else {
        return 1;
    };
    let (Some(la), Some(lb)) = (link_of(i64::from(a)), link_of(i64::from(b))) else {
        return 1;
    };
    let want = pair_key(la, lb);
    let first = rails.iter().find(|r| pair_key(r.a, r.b) == want);
    if first.is_some_and(|r| !r.secondary) {
        0
    } else {
        1
    }
}

fn apply_figures(map: &mut RailMap, id: TrackId, el: &ActiveElement) {
    let clamp_speed = |s: i64| s.clamp(10, 400) as f64;
    let Some(track) = map.track(id) else {
        return;
    };
    let rails = track.subtype().rails();
    let main = if rails.len() == 2 {
        main_rail_of(&rails, el.tag)
    } else {
        0
    };
    if let Some(&len) = el.lengths.get(main)
        && len > 0
    {
        map.set_main_length(id, len as f64);
    }
    if let Some(&spd) = el.speeds.get(main)
        && spd > 0
    {
        map.set_main_speed(id, clamp_speed(spd));
    }
    if rails.len() == 2 {
        let other = if main == 0 { 1 } else { 0 };
        if let Some(&len) = el.lengths.get(other)
            && len > 0
        {
            map.set_secondary_length(id, len as f64);
        }
        if let Some(&spd) = el.speeds.get(other)
            && spd > 0
        {
            map.set_secondary_speed(id, clamp_speed(spd));
        }
    }
}

/// why: (0, 0) is what RailOS writes when no home was ever set.
fn home_view_of([h, v]: [i64; 2]) -> Option<HomeView> {
    if h == 0 && v == 0 {
        return None;
    }
    let left = h as f64 - 0.5;
    let top = -(v as f64) + 0.5;
    Some(HomeView {
        left,
        bottom: top - RAILOS_SCREEN_ROWS,
        right: left + RAILOS_SCREEN_COLUMNS,
        top,
    })
}

/// why: the caller decodes Windows-1252 via `decode_railos_text`; this returns `InvalidRailosFileError` when the text is not a railway.
pub fn convert_railos_railway(
    text: &str,
    images: &[RailosImageFile],
) -> Result<RailosRailwayResult, InvalidRailosFileError> {
    let rly = read_rly(text)?;
    if rly.active.is_empty() {
        return Err(InvalidRailosFileError(
            "The RailOS railway has no track.".to_owned(),
        ));
    }
    let counts = RailosRailwayCounts {
        track_elements: rly.active.len(),
        other_elements: rly.inactive.len(),
        labels: rly.texts.len(),
    };
    let (mut map, mut warnings) = RailwayBuilder::new(&rly).build()?;
    map.set_home(home_view_of(rly.home));
    let picture_warnings = place_railos_pictures(&mut map, &rly.pictures, images);
    warnings.extend(picture_warnings);
    Ok(RailosRailwayResult {
        map,
        warnings,
        counts,
    })
}
