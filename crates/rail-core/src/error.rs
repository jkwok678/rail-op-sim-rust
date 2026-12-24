//! What a railway refuses to do, worded as the app shows it.

// why: the shared library returns these so the app can show them; the C++ editor used QMessageBox.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RailwayError {
    #[error("An element already exists at ({x}, {y}).")]
    ElementAlreadyExists { x: i32, y: i32 },
    #[error("Cannot add track at ({x}, {y}): a non-track element already exists.")]
    NonTrackElementExists { x: i32, y: i32 },
    #[error("No element found at ({x}, {y}).")]
    ElementNotFound { x: i32, y: i32 },
    #[error("Not all tracks are connected.")]
    TrackNotConnected,
    #[error("There are zero tracks stored.")]
    ZeroTrack,
    #[error("{0}")]
    LinkedTrack(String),
}
