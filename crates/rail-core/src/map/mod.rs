//! The map: elements on a grid, their names, and the pictures behind them.

pub mod area;
mod check;
pub mod connectivity;
mod edit;
mod edit_record;
pub mod home_view;
mod ids;
mod load;
#[cfg(test)]
mod picture_files;
pub mod picture_size;
pub mod pictures;
mod platform;
mod rail_map;
mod serialized;
mod store;
mod text_linking;
mod track_edit;

pub use area::{AreaValues, MapArea, MapPiece};
pub use edit_record::EditRecord;
pub use home_view::HomeView;
pub use ids::{
    ConcourseId, ElementRef, NamedLocationId, NamedRef, ParapetId, PictureId, TextId, TrackId,
};
pub use load::{InvalidMapError, LoadError};
pub use rail_map::RailMap;
pub use serialized::{
    SERIALIZED_MAP_VERSION, SerializedDirection, SerializedMap, SerializedNamedElement,
    SerializedParapet, SerializedText, SerializedTrack,
};
pub use text_linking::{NameChoice, Naming};

#[cfg(test)]
mod tests;
