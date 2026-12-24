//! Opening a railway file as something to draw.

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

use rail_core::map::{LoadError, RailMap};

use crate::{
    art::{ArtError, ArtLibrary},
    piece_art::PieceArt,
    scene::MapScene,
    scene_builder,
};

const BUNDLED_NAME: &str = "Lea Valley.railway.yaml";
const BUNDLED: &str = include_str!("../../../test-data/Lea Valley.railway.yaml");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The Lea Valley railway, built into the app.
    Bundled,
    File(PathBuf),
}

impl Source {
    /// The file's name, without its folders.
    pub fn name(&self) -> String {
        match self {
            Source::Bundled => BUNDLED_NAME.to_owned(),
            Source::File(path) => path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
        }
    }
}

#[derive(Debug)]
pub enum OpenError {
    Read(io::Error),
    Load(LoadError),
    Art(ArtError),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Read(error) => write!(f, "The file could not be read. {error}"),
            OpenError::Load(error) => error.fmt(f),
            OpenError::Art(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for OpenError {}

fn read(path: &Path) -> Result<String, OpenError> {
    fs::read_to_string(path).map_err(OpenError::Read)
}

/// Reads, checks and lays out a railway. It can take a while, so call it off
/// the main thread.
pub fn load(source: &Source, art: &ArtLibrary) -> Result<MapScene, OpenError> {
    let text;
    let yaml = match source {
        Source::Bundled => BUNDLED,
        Source::File(path) => {
            text = read(path)?;
            &text
        }
    };
    let map = RailMap::from_yaml(yaml).map_err(OpenError::Load)?;
    let pieces = PieceArt::new(art).map_err(OpenError::Art)?;
    Ok(scene_builder::from_map(&pieces, &map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_railway_lays_out_every_part() {
        let art = ArtLibrary::load().unwrap();
        let map = RailMap::from_yaml(BUNDLED).unwrap();
        let scene = load(&Source::Bundled, &art).unwrap();
        assert!(map.total_track() > 1000, "{}", map.total_track());
        assert!(scene.cells.len() > map.total_track());
        assert_eq!(scene.labels.len(), map.texts().count());
    }

    #[test]
    fn a_missing_file_says_that_it_could_not_be_read() {
        let art = ArtLibrary::load().unwrap();
        let source = Source::File(PathBuf::from("/nowhere/none.yaml"));
        assert_eq!(source.name(), "none.yaml");
        let error = load(&source, &art).unwrap_err();
        assert!(error.to_string().starts_with("The file could not be read."));
    }
}
