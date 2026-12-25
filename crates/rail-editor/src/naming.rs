//! Which elements can have a name, and giving them one.

use rail_core::{
    elements::Font,
    map::{NamedRef, RailMap},
    track::TrackKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameableKind {
    NamedLocation,
    Concourse,
    Platform,
    BridgeUnderpass,
}

/// why: a cell can hold more than one nameable thing, and the click names the first of
/// named location, concourse, bridge or underpass, then platform.
pub fn nameable_kind_at(map: &RailMap, x: i32, y: i32) -> Option<NameableKind> {
    if map.named_location_at(x, y).is_some() {
        return Some(NameableKind::NamedLocation);
    }
    if map.concourse_at(x, y).is_some() {
        return Some(NameableKind::Concourse);
    }
    let track = map.track_at(x, y)?;
    if track.kind() == TrackKind::BridgeUnderpass {
        Some(NameableKind::BridgeUnderpass)
    } else {
        track.has_platform().then_some(NameableKind::Platform)
    }
}

fn element_of(map: &RailMap, x: i32, y: i32, kind: NameableKind) -> Option<NamedRef> {
    match kind {
        NameableKind::NamedLocation => map.named_location_at(x, y).map(NamedRef::NamedLocation),
        NameableKind::Concourse => map.concourse_at(x, y).map(NamedRef::Concourse),
        NameableKind::Platform | NameableKind::BridgeUnderpass => {
            map.track_id_at(x, y).map(NamedRef::Track)
        }
    }
}

/// The name of the element of that kind, empty while it has none, or `None` when there is no such element.
pub fn name_at(map: &RailMap, x: i32, y: i32, kind: NameableKind) -> Option<String> {
    let element = element_of(map, x, y, kind)?;
    let text = map.name_of(element).and_then(|id| map.text(id));
    Some(text.map_or_else(String::new, |text| text.readable_text().to_owned()))
}

/// Names the element, or takes its name off when `name` is empty.
pub fn set_element_name(map: &mut RailMap, x: i32, y: i32, kind: NameableKind, name: &str) {
    let Some(element) = element_of(map, x, y, kind) else {
        return;
    };
    if let Some(text) = map.name_of(element) {
        map.change_delete_text(text, name, !name.is_empty());
    } else if !name.is_empty() {
        // why: a new name spreads to the unnamed elements of the same station.
        map.create_add_link_text(x, y, name, true, Font::new("JetBrains Mono", 12.0));
    }
}

#[cfg(test)]
mod tests;
