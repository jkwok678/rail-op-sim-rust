//! Opening files and scenarios as something to draw and operate.

use std::{path::PathBuf, sync::Arc};

use rail_core::map::connectivity::{ConnectivityReport, connectivity_report};
use rail_session::documents::{
    self, Document, DocumentError, RailwayFile, Scenario, TimetableFile, load_scenario,
};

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
    /// A railway or a timetable.
    File(PathBuf),
    /// A railway and its timetable picked together. A later file of a kind
    /// stands in for an earlier one.
    Files(Vec<PathBuf>),
    /// A bundled scenario and one of its timetables.
    Scenario {
        scenario: &'static Scenario,
        timetable: &'static str,
    },
}

/// What a source held, the railway laid out ready to draw.
#[derive(Default)]
pub struct Loaded {
    pub railway: Option<LoadedRailway>,
    pub timetable: Option<TimetableFile>,
}

pub struct LoadedRailway {
    pub file: RailwayFile,
    pub scene: MapScene,
    pub report: ConnectivityReport,
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error(transparent)]
    Document(#[from] DocumentError),
    #[error(transparent)]
    Art(#[from] ArtError),
}

/// Reads, checks and lays out what a source holds. It can take a while, so call
/// it off the main thread.
pub fn load(source: &Source, art: &ArtLibrary) -> Result<Loaded, OpenError> {
    let documents = match source {
        Source::Bundled => vec![documents::parse_document(BUNDLED_NAME, BUNDLED)?],
        Source::File(path) => vec![documents::read_document(path)?],
        Source::Files(paths) => paths
            .iter()
            .map(|path| documents::read_document(path))
            .collect::<Result<_, _>>()?,
        Source::Scenario {
            scenario,
            timetable,
        } => {
            let (railway, timetable) = load_scenario(scenario, timetable)?;
            vec![Document::Railway(railway), Document::Timetable(timetable)]
        }
    };
    let mut loaded = Loaded::default();
    for document in documents {
        match document {
            Document::Railway(file) => {
                let pieces = PieceArt::new(art)?;
                loaded.railway = Some(LoadedRailway {
                    scene: scene_builder::from_map(&pieces, &file.map),
                    report: connectivity_report(&file.map),
                    file,
                });
            }
            Document::Timetable(file) => loaded.timetable = Some(file),
        }
    }
    Ok(loaded)
}

/// The railway of an opened save, laid out ready to draw.
pub fn lay_out(file: RailwayFile, art: &ArtLibrary) -> Result<LoadedRailway, OpenError> {
    let pieces = PieceArt::new(art)?;
    Ok(LoadedRailway {
        scene: scene_builder::from_map(&pieces, &Arc::clone(&file.map)),
        report: connectivity_report(&file.map),
        file,
    })
}

#[cfg(test)]
mod tests {
    use rail_core::map::RailMap;

    use super::*;

    #[test]
    fn the_bundled_railway_lays_out_every_part() {
        let art = ArtLibrary::load().unwrap();
        let map = RailMap::from_yaml(BUNDLED).unwrap();
        let loaded = load(&Source::Bundled, &art).unwrap();
        let scene = loaded.railway.unwrap().scene;
        assert!(map.total_track() > 1000, "{}", map.total_track());
        assert!(scene.cells.len() > map.total_track());
        assert_eq!(scene.labels.len(), map.texts().count());
        assert!(loaded.timetable.is_none());
    }

    #[test]
    fn a_missing_file_says_that_it_could_not_be_read() {
        let art = ArtLibrary::load().unwrap();
        let source = Source::File(PathBuf::from("/nowhere/none.yaml"));
        let error = load(&source, &art).err().unwrap().to_string();
        assert!(
            error.starts_with("none.yaml: The file could not be read."),
            "{error}"
        );
    }
}
