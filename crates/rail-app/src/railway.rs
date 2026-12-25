//! Opening files and scenarios as something to draw and operate.

use std::path::PathBuf;

use rail_session::documents::{
    self, Document, DocumentError, RailwayFile, Scenario, TimetableFile, load_scenario,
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

/// What a source held.
#[derive(Default)]
pub struct Loaded {
    pub railway: Option<LoadedRailway>,
    pub timetable: Option<TimetableFile>,
}

pub struct LoadedRailway {
    pub file: RailwayFile,
    /// The file it was read from.
    pub path: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error(transparent)]
    Document(#[from] DocumentError),
}

/// Reads and checks what a source holds. It can take a while, so call it off
/// the main thread.
pub fn load(source: &Source) -> Result<Loaded, OpenError> {
    let read = |path: &PathBuf| {
        documents::read_document(path).map(|document| (document, Some(path.clone())))
    };
    let documents = match source {
        Source::Bundled => vec![(documents::parse_document(BUNDLED_NAME, BUNDLED)?, None)],
        Source::File(path) => vec![read(path)?],
        Source::Files(paths) => paths.iter().map(read).collect::<Result<_, _>>()?,
        Source::Scenario {
            scenario,
            timetable,
        } => {
            let (railway, timetable) = load_scenario(scenario, timetable)?;
            vec![
                (Document::Railway(railway), None),
                (Document::Timetable(timetable), None),
            ]
        }
    };
    let mut loaded = Loaded::default();
    for (document, path) in documents {
        match document {
            Document::Railway(file) => loaded.railway = Some(LoadedRailway { file, path }),
            Document::Timetable(file) => loaded.timetable = Some(file),
        }
    }
    Ok(loaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_railway_is_read() {
        let loaded = load(&Source::Bundled).unwrap();
        let railway = loaded.railway.unwrap();
        assert!(railway.file.map.total_track() > 1000);
        assert_eq!(railway.path, None);
        assert!(loaded.timetable.is_none());
    }

    #[test]
    fn a_missing_file_says_that_it_could_not_be_read() {
        let source = Source::File(PathBuf::from("/nowhere/none.yaml"));
        let error = load(&source).err().unwrap().to_string();
        assert!(
            error.starts_with("none.yaml: The file could not be read."),
            "{error}"
        );
    }
}
