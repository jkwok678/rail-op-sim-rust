//! Opening files and scenarios as something to draw and operate.

use std::{path::PathBuf, sync::Arc};

use rail_session::documents::{
    self, Document, DocumentError, DocumentFileFormat, RailwayFile, Scenario, TimetableFile,
    load_scenario,
};

use crate::railos_import::{
    convert_railos_files, is_railos_image_path, is_railos_path, read_railos_source_files,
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
    pub warnings: Vec<String>,
    pub imported_names: Vec<String>,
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
    #[error("{0}")]
    Railos(String),
}

fn load_railos_paths(paths: &[PathBuf]) -> Result<Loaded, OpenError> {
    let source_files = read_railos_source_files(paths).map_err(OpenError::Railos)?;
    let imported = convert_railos_files(&source_files).map_err(OpenError::Railos)?;
    let mut loaded = Loaded {
        warnings: imported.warnings,
        ..Loaded::default()
    };
    if let Some(railway) = imported.railway {
        let data = Arc::new(railway.map.to_serialized());
        loaded.imported_names.push(railway.name.clone());
        loaded.railway = Some(LoadedRailway {
            file: RailwayFile {
                name: railway.name,
                data,
                map: railway.map,
                format: DocumentFileFormat::Yaml,
            },
            // why: saving should prompt for a .yaml/.json file rather than overwrite the original .rly.
            path: None,
        });
    }
    if let Some(timetable) = imported.timetable {
        loaded.imported_names.push(timetable.name.clone());
        loaded.timetable = Some(TimetableFile {
            name: timetable.name,
            timetable: timetable.timetable,
            format: DocumentFileFormat::Yaml,
        });
    }
    Ok(loaded)
}

/// Reads and checks what a source holds. It can take a while, so call it off
/// the main thread.
pub fn load(source: &Source) -> Result<Loaded, OpenError> {
    let read = |path: &PathBuf| {
        documents::read_document(path).map(|document| (document, Some(path.clone())))
    };
    let mut loaded = Loaded::default();
    let documents = match source {
        Source::Bundled => vec![(documents::parse_document(BUNDLED_NAME, BUNDLED)?, None)],
        Source::File(path) if is_railos_path(path) => {
            return load_railos_paths(std::slice::from_ref(path));
        }
        Source::File(path) => vec![read(path)?],
        Source::Files(paths) => {
            let has_railos = paths.iter().any(|path| is_railos_path(path));
            if has_railos {
                let (railos_paths, other_paths): (Vec<PathBuf>, Vec<PathBuf>) = paths
                    .iter()
                    .cloned()
                    .partition(|path| is_railos_path(path) || is_railos_image_path(path));
                loaded = load_railos_paths(&railos_paths)?;
                other_paths.iter().map(read).collect::<Result<_, _>>()?
            } else {
                paths.iter().map(read).collect::<Result<_, _>>()?
            }
        }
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
