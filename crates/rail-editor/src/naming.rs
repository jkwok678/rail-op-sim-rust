//! Which elements can have a name, and giving them one.

use rail_core::map::RailMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameableKind {
    NamedLocation,
    Concourse,
    Platform,
    BridgeUnderpass,
}

/// why: a cell can hold more than one nameable thing, and the click names the first of
/// named location, concourse, bridge or underpass, then platform.
pub fn nameable_kind_at(_map: &RailMap, _x: i32, _y: i32) -> Option<NameableKind> {
    unreachable!("not written yet")
}

/// The name of the element of that kind, empty while it has none, or `None` when there is no such element.
pub fn name_at(_map: &RailMap, _x: i32, _y: i32, _kind: NameableKind) -> Option<String> {
    unreachable!("not written yet")
}

/// Names the element, or takes its name off when `name` is empty.
pub fn set_element_name(_map: &mut RailMap, _x: i32, _y: i32, _kind: NameableKind, _name: &str) {
    unreachable!("not written yet")
}
