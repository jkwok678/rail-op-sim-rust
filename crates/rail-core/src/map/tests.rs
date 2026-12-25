//! Tests of the map.

mod connectivity;
mod connectivity_report;
mod editing;
mod elements;
mod linked_tracks;
mod paths;
mod pictures;
mod platform;
mod round_trip;
mod serialization;
mod text_linking;

use super::*;
use crate::elements::Font;
use crate::enums::{LinkedType, StraightType};
use crate::track::{Subtype, TrackData};

fn font() -> Font {
    Font::new("Arial", 12.0)
}

fn data(subtype: Subtype) -> TrackData {
    TrackData::new(subtype)
}

fn add(map: &mut RailMap, subtype: Subtype, x: i32, y: i32) -> TrackId {
    map.add_track(data(subtype), x, y).unwrap()
}

fn straight_h(map: &mut RailMap, x: i32, y: i32) -> TrackId {
    add(map, Subtype::Straight(StraightType::StraightH), x, y)
}

fn linked(map: &mut RailMap, subtype: LinkedType, x: i32, y: i32) -> TrackId {
    add(map, Subtype::Linked(subtype), x, y)
}

/// The label at a cell's named element, if it has one.
fn reading(map: &RailMap, x: i32, y: i32) -> Option<String> {
    let text = map.name_of(map.named_element_at(x, y)?)?;
    Some(map.text(text)?.readable_text().to_owned())
}

fn name_at(map: &RailMap, x: i32, y: i32) -> Option<TextId> {
    map.name_of(map.named_element_at(x, y)?)
}

fn texts(map: &RailMap) -> usize {
    map.texts().count()
}
