//! The part of a railway that is on screen when it is opened.

use serde::{Deserialize, Serialize};

/// why: the edges of the view in cells, +Y up, with a cell's centre on its whole
/// coordinate. A rectangle suits a window of any size, where a zoom level would
/// not, and its edges seldom fall between two cells.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(expecting = "a home view")]
pub struct HomeView {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}
