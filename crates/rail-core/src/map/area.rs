//! Edits to every piece in a block of cells.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::ids::{NamedRef, PictureId, TextId, TrackId};
use super::picture_size::{PictureSize, picture_size};
use super::pictures::{
    InvalidPictureError, Picture, SerializedPictures, distinct_images, picture_total_problem,
    serialize_pictures,
};
use super::store::Change;
use super::{LoadError, RailMap, SerializedMap, SerializedText, SerializedTrack};
use crate::track::{Track, Turn, turn_link, turn_parapet, turn_track};

/// why: whole cells with every edge included, so an area of one cell has equal edges. +Y is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapArea {
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
    pub top: i32,
}

/// why: plain data that shares only images with a map, so it outlives edits and can be sent as JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct MapPiece {
    pub width: i32,
    pub height: i32,
    /// why: a whole saved map, so the loader takes it as it is; positions count from the bottom left cell.
    pub contents: SerializedMap,
}

/// What to set on every piece of track in an area; `None` leaves a value alone.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AreaValues {
    pub speed: Option<f64>,
    pub length: Option<f64>,
}

impl MapArea {
    pub fn between(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        Self {
            left: x1.min(x2),
            bottom: y1.min(y2),
            right: x1.max(x2),
            top: y1.max(y2),
        }
    }

    /// why: a label lies between cells, and counts as in the one it is drawn in.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let cell_x = (x + 0.5).floor();
        let cell_y = (y + 0.5).floor();
        cell_x >= f64::from(self.left)
            && cell_x <= f64::from(self.right)
            && cell_y >= f64::from(self.bottom)
            && cell_y <= f64::from(self.top)
    }

    fn contains_cell(&self, x: i32, y: i32) -> bool {
        (self.left..=self.right).contains(&x) && (self.bottom..=self.top).contains(&y)
    }

    /// why: only a picture wholly inside goes with an area, as in RailOS, so work on the track leaves a large one beneath it alone.
    fn contains_picture(&self, picture: &Picture) -> bool {
        let size = picture_size(picture.image());
        let left = picture.location_x();
        let top = picture.location_y();
        left >= f64::from(self.left) - 0.5
            && left + size.width <= f64::from(self.right) + 0.5
            && top - size.height >= f64::from(self.bottom) - 0.5
            && top <= f64::from(self.top) + 0.5
    }
}

/// Every element that can carry a name, with its cell.
fn nameable_elements(map: &RailMap) -> Vec<(NamedRef, i32, i32)> {
    let tracks = map.tracks().map(|(id, t)| (NamedRef::Track(id), t.x, t.y));
    let locations = map
        .named_locations()
        .map(|(id, e)| (NamedRef::NamedLocation(id), e.x, e.y));
    let concourses = map
        .concourses()
        .map(|(id, e)| (NamedRef::Concourse(id), e.x, e.y));
    tracks.chain(locations).chain(concourses).collect()
}

fn names_on(map: &RailMap, elements: &[(NamedRef, i32, i32)]) -> BTreeSet<TextId> {
    elements
        .iter()
        .filter_map(|&(element, ..)| map.name_of(element))
        .collect()
}

/// why: a named location on track goes first and leaves the track, as it is what the author sees on top.
pub fn delete_top_element(map: &mut RailMap, x: i32, y: i32) -> bool {
    let element = map.named_element_at(x, y);
    let name = element.and_then(|e| map.name_of(e));
    // why: deleting an element that still has its name takes the name from the whole station.
    if let (Some(element), Some(_)) = (element, name) {
        map.set_name(element, None);
    }
    let deleted = map.delete_element(x, y);
    if let Some(name) = name {
        map.delete_text_if_unused(name);
    }
    deleted
}

pub fn delete_cell(map: &mut RailMap, x: i32, y: i32) -> bool {
    let deleted = delete_top_element(map, x, y);
    if map.has_track_at(x, y) {
        delete_top_element(map, x, y);
    }
    deleted
}

/// why: goes through the elements, because an area dragged while zoomed out can hold a million empty cells.
pub fn delete_area(map: &mut RailMap, area: MapArea) {
    let mut nameable = nameable_elements(map);
    nameable.retain(|&(_, x, y)| area.contains_cell(x, y));
    let parapets: Vec<(i32, i32)> = map
        .parapets()
        .filter(|(_, p)| area.contains_cell(p.x, p.y))
        .map(|(_, p)| (p.x, p.y))
        .collect();
    let names_taken = names_on(map, &nameable);

    map.deferring_revalidation(|map| {
        // why: deleting an element that still has its name takes the name from the whole station.
        for &(element, ..) in &nameable {
            map.set_name(element, None);
        }
        let cells = nameable.iter().map(|&(_, x, y)| (x, y));
        for (x, y) in cells.chain(parapets) {
            delete_cell(map, x, y);
        }
    });

    let names_left = names_on(map, &nameable_elements(map));
    let gone: Vec<TextId> = map
        .texts()
        .filter(|(id, text)| {
            !names_left.contains(id)
                && (names_taken.contains(id) || area.contains(text.location_x(), text.location_y()))
        })
        .map(|(id, _)| id)
        .collect();
    // why: nothing carries these, so there is no need to search every element for each.
    for id in gone {
        map.write(Change::Text(id, None));
    }

    let pictures: Vec<PictureId> = map
        .pictures()
        .filter(|(_, p)| area.contains_picture(p))
        .map(|(id, _)| id)
        .collect();
    for id in pictures {
        map.delete_picture(id);
    }
}

fn tracks_in(map: &RailMap, area: MapArea) -> Vec<TrackId> {
    map.tracks()
        .filter(|(_, t)| area.contains_cell(t.x, t.y))
        .map(|(id, _)| id)
        .collect()
}

pub fn set_area_values(map: &mut RailMap, area: MapArea, values: AreaValues) {
    for id in tracks_in(map, area) {
        // why: the setters for the second rail ignore a track that has only one.
        if let Some(speed) = values.speed {
            map.set_main_speed(id, speed);
            map.set_secondary_speed(id, speed);
        }
        if let Some(length) = values.length {
            map.set_main_length(id, length);
            map.set_secondary_length(id, length);
        }
    }
}

fn allow_every_route(map: &mut RailMap, id: TrackId) {
    // why: a track refuses every pair it cannot carry, which keeps one-way track one-way.
    map.edit_slot(id, |slot| {
        for entry in 0..=8 {
            for exit in 0..=8 {
                slot.track.add_preferred_direction(entry, exit);
            }
        }
    });
}

/// why: the check afterwards removes what cannot be followed, such as routes that meet head on, as any later edit would.
pub fn allow_both_directions(map: &mut RailMap, area: MapArea) {
    map.deferring_revalidation(|map| {
        for id in tracks_in(map, area) {
            allow_every_route(map, id);
            // why: the two ends of a portal are one piece of track, and a route into one that cannot leave the other is broken.
            if let Some(partner) = map.linked_partner(id) {
                allow_every_route(map, partner);
            }
        }
    });
}

fn named_elements(saved: &SerializedMap) -> impl Iterator<Item = Option<usize>> {
    let tracks = saved.tracks.iter().map(|t| t.text_index);
    let locations = saved.named_locations.iter().map(|e| e.text_index);
    let concourses = saved.concourses.iter().map(|e| e.text_index);
    tracks.chain(locations).chain(concourses)
}

fn text_indexes(saved: &SerializedMap) -> BTreeSet<usize> {
    named_elements(saved).flatten().collect()
}

pub fn copy_area(map: &RailMap, area: MapArea, names: bool) -> MapPiece {
    let saved = map.to_serialized();
    let names_on_map = text_indexes(&saved);
    let inside = |x: i32, y: i32| area.contains_cell(x, y);

    let mut contents = SerializedMap {
        version: saved.version,
        image_size: saved.image_size,
        tracks: saved.tracks,
        named_locations: saved.named_locations,
        concourses: saved.concourses,
        parapets: saved.parapets,
        texts: Vec::new(),
        home: None,
        pictures: None,
    };
    contents.tracks.retain(|t| inside(t.x, t.y));
    contents.named_locations.retain(|e| inside(e.x, e.y));
    contents.concourses.retain(|e| inside(e.x, e.y));
    contents.parapets.retain(|p| inside(p.x, p.y));
    let pictures: Vec<&Picture> = map
        .pictures()
        .map(|(_, p)| p)
        .filter(|p| area.contains_picture(p))
        .collect();
    if !pictures.is_empty() {
        contents.pictures = Some(serialize_pictures(pictures));
    }

    let names_inside = text_indexes(&contents);
    let mut new_index = BTreeMap::new();
    for (index, text) in saved.texts.into_iter().enumerate() {
        let kept = if names_on_map.contains(&index) {
            names && names_inside.contains(&index)
        } else {
            area.contains(text.x, text.y)
        };
        if kept {
            new_index.insert(index, contents.texts.len());
            contents.texts.push(text);
        }
    }

    let renumber = |index: &mut Option<usize>| {
        *index = index.and_then(|i| new_index.get(&i).copied());
    };
    let shift = |x: &mut i32, y: &mut i32| {
        *x = x.saturating_sub(area.left);
        *y = y.saturating_sub(area.bottom);
    };
    let (left, bottom) = (f64::from(area.left), f64::from(area.bottom));
    for track in &mut contents.tracks {
        renumber(&mut track.text_index);
        shift(&mut track.x, &mut track.y);
        track.linked_to = track
            .linked_to
            .filter(|&[x, y]| area.contains(x, y))
            .map(|[x, y]| [x - left, y - bottom]);
    }
    for element in contents
        .named_locations
        .iter_mut()
        .chain(&mut contents.concourses)
    {
        renumber(&mut element.text_index);
        shift(&mut element.x, &mut element.y);
    }
    for parapet in &mut contents.parapets {
        shift(&mut parapet.x, &mut parapet.y);
    }
    for text in &mut contents.texts {
        text.x -= left;
        text.y -= bottom;
    }
    for place in contents.pictures.iter_mut().flat_map(|p| &mut p.places) {
        place.x -= left;
        place.y -= bottom;
    }

    MapPiece {
        width: area.right.saturating_sub(area.left).saturating_add(1),
        height: area.top.saturating_sub(area.bottom).saturating_add(1),
        contents,
    }
}

fn station_names(piece: &MapPiece) -> BTreeSet<&str> {
    text_indexes(&piece.contents)
        .into_iter()
        .filter_map(|i| piece.contents.texts.get(i))
        .map(|text| text.readable_text.as_str())
        .collect()
}

/// Takes these names off the map, and returns which element had which.
fn take_names_off(map: &mut RailMap, names: &BTreeSet<&str>) -> Vec<(NamedRef, String)> {
    let mut taken = Vec::new();
    let mut texts = BTreeSet::new();
    for (element, ..) in nameable_elements(map) {
        let Some(id) = map.name_of(element) else {
            continue;
        };
        let Some(text) = map.text(id) else {
            continue;
        };
        if !names.contains(text.readable_text()) {
            continue;
        }
        taken.push((element, text.readable_text().to_owned()));
        texts.insert(id);
        map.set_name(element, None);
    }
    for id in texts {
        map.write(Change::Text(id, None));
    }
    taken
}

/// why: a name goes from cell to cell, so each element named may let the next one be named too.
fn spread_names<T>(
    map: &mut RailMap,
    elements: Vec<T>,
    element_of: impl Fn(&T) -> NamedRef,
    try_to_name: impl Fn(&mut RailMap, &T),
) {
    let mut unnamed = elements;
    unnamed.retain(|e| !map.is_named(element_of(e)));
    loop {
        for element in &unnamed {
            // why: naming one can name the rest of its station, which must not then be asked about the next station.
            if !map.is_named(element_of(element)) {
                try_to_name(map, element);
            }
        }
        let before = unnamed.len();
        unnamed.retain(|e| !map.is_named(element_of(e)));
        if unnamed.len() == before {
            return;
        }
    }
}

/// why: the element's own cell too, because a named location and the track under it can both hold the name.
const TOUCHING_CELLS: [(i32, i32); 5] = [(0, 0), (0, 1), (0, -1), (1, 0), (-1, 0)];

fn cell_of(map: &RailMap, element: NamedRef) -> Option<(i32, i32)> {
    match element {
        NamedRef::Track(id) => map.track(id).map(|t| (t.x, t.y)),
        NamedRef::NamedLocation(id) => map.named_location(id).map(|e| (e.x, e.y)),
        NamedRef::Concourse(id) => map.concourse(id).map(|e| (e.x, e.y)),
    }
}

fn touching_label(map: &RailMap, element: NamedRef, name: &str) -> Option<TextId> {
    let (at_x, at_y) = cell_of(map, element)?;
    TOUCHING_CELLS.iter().find_map(|&(dx, dy)| {
        let (x, y) = (at_x.checked_add(dx)?, at_y.checked_add(dy)?);
        let under = map.track_id_at(x, y).map(NamedRef::Track);
        [map.named_element_at(x, y), under]
            .into_iter()
            .flatten()
            .filter_map(|near| map.name_of(near))
            .find(|&id| map.text(id).is_some_and(|t| t.readable_text() == name))
    })
}

fn takes_name_of_neighbour(map: &RailMap, element: NamedRef) -> bool {
    match element {
        NamedRef::Track(id) => map.track(id).is_some_and(Track::has_platform),
        NamedRef::NamedLocation(_) | NamedRef::Concourse(_) => true,
    }
}

/// The cells a piece covers when its bottom left cell is put at `at`.
pub fn area_of_piece(piece: &MapPiece, at: (i32, i32)) -> MapArea {
    let (x, y) = at;
    MapArea {
        left: x,
        bottom: y,
        right: x.saturating_add(piece.width.saturating_sub(1)),
        top: y.saturating_add(piece.height.saturating_sub(1)),
    }
}

/// why: the map refuses the picture that is too much, but by then the rest of the piece is on it.
fn check_pictures_fit(
    map: &RailMap,
    piece: &MapPiece,
    area: MapArea,
) -> Result<(), InvalidPictureError> {
    let Some(pictures) = &piece.contents.pictures else {
        return Ok(());
    };
    let staying = map
        .pictures()
        .filter(|(_, p)| !area.contains_picture(p))
        .map(|(_, p)| p.image());
    let images = distinct_images(staying.chain(&pictures.images));
    match picture_total_problem(images.iter().map(Arc::as_ref)) {
        Some(problem) => Err(InvalidPictureError(problem)),
        None => Ok(()),
    }
}

/// why: a move must delete and place inside one `deferring_revalidation`, as `move_area` does, or the track around the gap loses its directions before the piece fills it.
pub fn place_piece(
    map: &mut RailMap,
    piece: &MapPiece,
    at: (i32, i32),
) -> Result<(), InvalidPictureError> {
    let area = area_of_piece(piece, at);
    check_pictures_fit(map, piece, area)?;
    map.deferring_revalidation(|map| {
        delete_area(map, area);
        let taken = take_names_off(map, &station_names(piece));
        map.add_saved_contents(&piece.contents, at.0, at.1)
            .map_err(|error| match error {
                LoadError::Picture(error) => error,
                // why: only a piece that reaches beyond its own size gets here, and none made from a map does.
                other => InvalidPictureError(other.to_string()),
            })?;

        // why: two places cannot share a name, but the rest of a station that the piece still touches is the same place.
        spread_names(
            map,
            taken,
            |&(element, _)| element,
            |map, (element, name)| {
                let label = touching_label(map, *element, name);
                map.set_name(*element, label);
            },
        );
        let mut placed = nameable_elements(map);
        placed.retain(|&(element, x, y)| {
            takes_name_of_neighbour(map, element) && area.contains_cell(x, y)
        });
        spread_names(
            map,
            placed,
            |&(element, ..)| element,
            |map, &(_, x, y)| {
                map.link_new_element_to_text(x, y);
            },
        );
        Ok(())
    })
}

/// why: +Y is up here and down in the link grid, so these cannot share the table of `turn_link`.
pub fn turn_point(point: (i32, i32), size: (i32, i32), turn: Turn) -> (i32, i32) {
    let (x, y) = point;
    let from_right = size.0.saturating_sub(1).saturating_sub(x);
    let from_top = size.1.saturating_sub(1).saturating_sub(y);
    match turn {
        Turn::Mirror => (from_right, y),
        Turn::Flip => (x, from_top),
        Turn::Right => (y, from_right),
        Turn::Left => (from_top, x),
        Turn::Half => (from_right, from_top),
    }
}

/// [`turn_point`] for what lies between cells.
fn turn_position((x, y): (f64, f64), size: (i32, i32), turn: Turn) -> (f64, f64) {
    let from_right = f64::from(size.0) - 1.0 - x;
    let from_top = f64::from(size.1) - 1.0 - y;
    match turn {
        Turn::Mirror => (from_right, y),
        Turn::Flip => (x, from_top),
        Turn::Right => (y, from_right),
        Turn::Left => (from_top, x),
        Turn::Half => (from_right, from_top),
    }
}

/// why: the map draws two pixels to a point, on cells of 32 pixels.
const POINTS_PER_CELL: f64 = 16.0;

/// why: only the canvas knows the real width, so this is RailOS's estimate: half the font height for each letter.
fn label_width(text: &SerializedText) -> f64 {
    let letters = u32::try_from(text.readable_text.encode_utf16().count()).unwrap_or(u32::MAX);
    f64::from(letters) * text.font.point_size / 2.0 / POINTS_PER_CELL
}

/// why: a label stays horizontal and grows right from its position, so its middle is what turns with the area.
fn turn_label(text: &mut SerializedText, size: (i32, i32), turn: Turn) {
    let half = label_width(text) / 2.0;
    let (x, y) = turn_position((text.x + half, text.y), size, turn);
    (text.x, text.y) = (x - half, y);
}

/// why: the picture itself is not turned, so its middle is what turns with the area, as in RailOS.
fn turn_pictures(pictures: &mut SerializedPictures, size: (i32, i32), turn: Turn) {
    for place in &mut pictures.places {
        let Some(image) = pictures.images.get(place.image) else {
            continue;
        };
        let PictureSize { width, height } = picture_size(image);
        let middle = (place.x + width / 2.0, place.y - height / 2.0);
        let (x, y) = turn_position(middle, size, turn);
        (place.x, place.y) = (x - width / 2.0, y + height / 2.0);
    }
}

fn turn_saved_link(link: i64, turn: Turn) -> i64 {
    u8::try_from(link).map_or(link, |link| turn_link(link, turn).into())
}

fn turn_saved_track(track: &mut SerializedTrack, size: (i32, i32), turn: Turn) {
    let turned = turn_track(track.data, turn);
    track.data = turned.data;
    (track.x, track.y) = turn_point((track.x, track.y), size, turn);
    if turned.swaps_rails {
        std::mem::swap(&mut track.main_speed, &mut track.secondary_speed);
        std::mem::swap(&mut track.main_length, &mut track.secondary_length);
    }
    if let Some([x, y]) = track.linked_to {
        let (x, y) = turn_position((x, y), size, turn);
        track.linked_to = Some([x, y]);
    }
    for pair in track.preferred_directions.iter_mut().flatten() {
        pair.entry = turn_saved_link(pair.entry, turn);
        pair.exit = turn_saved_link(pair.exit, turn);
    }
}

pub fn turn_piece(piece: &MapPiece, turn: Turn) -> MapPiece {
    let size = (piece.width, piece.height);
    let mut contents = piece.contents.clone();
    for track in &mut contents.tracks {
        turn_saved_track(track, size, turn);
    }
    for element in contents
        .named_locations
        .iter_mut()
        .chain(&mut contents.concourses)
    {
        (element.x, element.y) = turn_point((element.x, element.y), size, turn);
    }
    for parapet in &mut contents.parapets {
        (parapet.x, parapet.y) = turn_point((parapet.x, parapet.y), size, turn);
        parapet.parapet_type = turn_parapet(parapet.parapet_type, turn);
    }
    for text in &mut contents.texts {
        turn_label(text, size, turn);
    }
    if let Some(pictures) = &mut contents.pictures {
        turn_pictures(pictures, size, turn);
    }
    let (width, height) = match turn {
        Turn::Left | Turn::Right => (piece.height, piece.width),
        Turn::Mirror | Turn::Flip | Turn::Half => size,
    };
    MapPiece {
        width,
        height,
        contents,
    }
}

/// why: the piece is taken before anything is deleted, so an area may move onto part of itself.
pub fn move_area(
    map: &mut RailMap,
    from: MapArea,
    to: (i32, i32),
    piece: &MapPiece,
) -> Result<(), InvalidPictureError> {
    map.deferring_revalidation(|map| {
        delete_area(map, from);
        place_piece(map, piece, to)
    })
}

/// How many pieces lie in the area, not counting those also in `except`.
///
/// why: the label of a station goes with the station, wherever it lies, so only other labels count.
pub fn count_pieces(map: &RailMap, area: MapArea, except: Option<MapArea>) -> usize {
    let nameable = nameable_elements(map);
    let names = names_on(map, &nameable);
    let wanted =
        |x: i32, y: i32| area.contains_cell(x, y) && !except.is_some_and(|e| e.contains_cell(x, y));
    let elements = nameable.iter().filter(|&&(_, x, y)| wanted(x, y)).count();
    let parapets = map.parapets().filter(|(_, p)| wanted(p.x, p.y)).count();
    let labels = map
        .texts()
        .filter(|(id, text)| {
            let (x, y) = (text.location_x(), text.location_y());
            !names.contains(id) && area.contains(x, y) && !except.is_some_and(|e| e.contains(x, y))
        })
        .count();
    let pictures = map
        .pictures()
        .filter(|(_, p)| area.contains_picture(p) && !except.is_some_and(|e| e.contains_picture(p)))
        .count();
    elements + parapets + labels + pictures
}

#[cfg(test)]
mod tests;
