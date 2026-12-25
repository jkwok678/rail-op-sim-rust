//! Editing a railway, as plain rules over the map: tools, undo, selection and what to draw over the map.

pub mod editor;
pub mod heatmap;
pub mod history;
pub mod image_size;
pub mod marks;
pub mod naming;
pub mod pieces;
pub mod pixel_step;
pub mod pointer;
pub mod timetable;
pub mod tools;

pub use editor::Editor;
