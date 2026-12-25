//! Import and export of RailOS `.rly` railways and `.ttb` timetables.

mod characters;
mod pictures;
mod pieces;
mod railway;
mod timetable;
mod timetable_writer;

pub use characters::{decode_railos_text, encode_railos_text};
pub use pictures::RailosImageFile;
pub use railway::{
    InvalidRailosFileError, RailosRailwayCounts, RailosRailwayResult, convert_railos_railway,
    railos_cell,
};
pub use timetable::{RAILOS_COMMANDS, RailosTimetableResult, convert_railos_timetable};
pub use timetable_writer::{RailosTimetableText, write_railos_timetable};

#[cfg(test)]
mod tests;
