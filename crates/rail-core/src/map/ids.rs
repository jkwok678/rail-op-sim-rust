//! Names for the slots of the map. One is never used for a second element.

macro_rules! id {
    ($($name:ident),+) => {$(
        /// why: numbered in the order elements are added, so iterating by id keeps
        /// the order of the file, and an element put back returns to its place.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub(super) u64);
    )+};
}

id!(
    TrackId,
    NamedLocationId,
    ConcourseId,
    ParapetId,
    TextId,
    PictureId
);

/// Something that fills a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementRef {
    Track(TrackId),
    NamedLocation(NamedLocationId),
    Concourse(ConcourseId),
    Parapet(ParapetId),
}

/// Something that can carry a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedRef {
    Track(TrackId),
    NamedLocation(NamedLocationId),
    Concourse(ConcourseId),
}
