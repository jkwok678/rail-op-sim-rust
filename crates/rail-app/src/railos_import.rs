//! App-level RailOS file import and export helpers.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rail_core::map::RailMap;
use rail_core::railos::{
    RailosImageFile, convert_railos_railway, convert_railos_timetable, decode_railos_text,
    encode_railos_text, write_railos_timetable,
};
use rail_core::timetable::{Timetable, parse_timetable};
use rail_session::documents::DocumentFileFormat;
use rail_session::file_stamp::file_safe;

/// why: matches `rail-session`'s `MAX_DOCUMENT_BYTES` so only files too large to be a railway are refused.
const MAX_DOCUMENT_BYTES: u64 = 100 * 1024 * 1024;

const IMAGE_EXTENSIONS: &[&str] = &["bmp", "gif", "jpeg", "jpg", "png"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailosSourceFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ImportedRailway {
    pub name: String,
    pub map: Arc<RailMap>,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct ImportedTimetable {
    pub name: String,
    pub timetable: Arc<Timetable>,
    pub summary: String,
}

/// why: either document may be missing, never both. A pick is one railway, one timetable, or both.
#[derive(Debug, Clone)]
pub struct RailosImport {
    pub railway: Option<ImportedRailway>,
    pub timetable: Option<ImportedTimetable>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailosDownloadNames {
    pub railway: Option<String>,
    pub timetable: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailosExport {
    pub file_name: String,
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

/// Warnings shown after an import dialog closes or a `.ttb` export finishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportNotice {
    pub file_names: Vec<String>,
    pub warnings: Vec<String>,
    pub exported: bool,
    pub expanded: bool,
}

impl ImportNotice {
    /// Builds a notice for an import result, or `None` if there were no warnings.
    pub fn from_import(result: &RailosImport) -> Option<Self> {
        if result.warnings.is_empty() {
            return None;
        }
        let mut file_names = Vec::new();
        if let Some(railway) = &result.railway {
            file_names.push(railway.name.clone());
        }
        if let Some(timetable) = &result.timetable {
            file_names.push(timetable.name.clone());
        }
        Some(Self {
            file_names,
            warnings: result.warnings.clone(),
            exported: false,
            expanded: false,
        })
    }

    /// Builds a notice for a `.ttb` export, or `None` if there were no warnings.
    pub fn from_export(file_name: impl Into<String>, warnings: Vec<String>) -> Option<Self> {
        if warnings.is_empty() {
            return None;
        }
        Some(Self {
            file_names: vec![file_name.into()],
            warnings,
            exported: true,
            expanded: false,
        })
    }
}

fn has_extension(name: &str, wanted: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            wanted
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

pub fn is_railos_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rly") || ext.eq_ignore_ascii_case("ttb"))
}

pub fn is_railos_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

fn base_name(name: &str) -> &str {
    name.rfind('.')
        .and_then(|dot| name.get(..dot))
        .unwrap_or(name)
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

fn read_bytes(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    // why: only a plain file is opened, as a pipe would never end, and the length read is checked directly.
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "It is not a file.",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).map_or(true, |len| len > limit) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "It is too large.",
        ));
    }
    Ok(bytes)
}

/// Reads candidate RailOS and image files into memory, rejecting non-files and oversized files.
pub fn read_railos_source_files(paths: &[PathBuf]) -> Result<Vec<RailosSourceFile>, String> {
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let bytes = read_bytes(path, MAX_DOCUMENT_BYTES)
            .map_err(|error| format!("{name}: The file could not be read. {error}"))?;
        files.push(RailosSourceFile { name, bytes });
    }
    Ok(files)
}

/// Converts a picked set of `.rly`, `.ttb`, and picture files into validated app documents.
///
/// why: runs the same converter as the CLI and passes each output through the same schema gate as an
/// opened file, so a refused set leaves the editor untouched.
pub fn convert_railos_files(files: &[RailosSourceFile]) -> Result<RailosImport, String> {
    let mut rly = Vec::new();
    let mut ttb = Vec::new();
    let mut images = Vec::new();

    for file in files {
        if has_extension(&file.name, &["rly"]) {
            rly.push(file);
        } else if has_extension(&file.name, &["ttb"]) {
            ttb.push(file);
        } else if has_extension(&file.name, IMAGE_EXTENSIONS) {
            images.push(file);
        } else {
            return Err(format!(
                "{} is not a RailOS file \u{2014} pick a .rly railway and/or a .ttb timetable.",
                file.name
            ));
        }
    }

    if rly.len() > 1 || ttb.len() > 1 || files.is_empty() {
        return Err("Pick one .rly railway, one .ttb timetable, or one of each.".to_owned());
    }

    let railway_file = rly.first().copied();
    let timetable_file = ttb.first().copied();

    if !images.is_empty() && railway_file.is_none() {
        return Err("Pick the .rly railway that uses these pictures along with them.".to_owned());
    }

    let mut warnings = Vec::new();
    let railway = if let Some(railway_file) = railway_file {
        let image_files: Vec<RailosImageFile> = images
            .iter()
            .map(|img| RailosImageFile {
                name: img.name.clone(),
                bytes: img.bytes.clone(),
            })
            .collect();
        let converted =
            convert_railos_railway(&decode_railos_text(&railway_file.bytes), &image_files)
                .map_err(|error| format!("{}: {error}", railway_file.name))?;
        let serialized = converted.map.to_serialized();
        let map = RailMap::from_serialized(&serialized)
            .map_err(|error| format!("{}: {error}", railway_file.name))?;
        let counts = converted.counts;
        let summary = format!(
            "{}, {}, {}",
            plural(counts.track_elements, "track element"),
            plural(counts.other_elements, "other element"),
            plural(counts.labels, "label"),
        );
        warnings.extend(converted.warnings);
        Some(ImportedRailway {
            name: railway_file.name.clone(),
            map: Arc::new(map),
            summary,
        })
    } else {
        None
    };

    let timetable = if let Some(timetable_file) = timetable_file {
        let title = base_name(&timetable_file.name);
        let converted =
            convert_railos_timetable(&decode_railos_text(&timetable_file.bytes), Some(title))
                .map_err(|error| format!("{}: {error}", timetable_file.name))?;
        let value = serde_json::to_value(&converted.timetable)
            .map_err(|error| format!("{}: {error}", timetable_file.name))?;
        let parsed =
            parse_timetable(value).map_err(|error| format!("{}: {error}", timetable_file.name))?;
        let summary = plural(parsed.services.len(), "service");
        warnings.extend(converted.warnings);
        Some(ImportedTimetable {
            name: timetable_file.name.clone(),
            timetable: Arc::new(parsed),
            summary,
        })
    } else {
        None
    };

    Ok(RailosImport {
        railway,
        timetable,
        warnings,
    })
}

pub fn railos_download_names(
    result: &RailosImport,
    format: DocumentFileFormat,
) -> RailosDownloadNames {
    let ext = match format {
        DocumentFileFormat::Json => "json",
        DocumentFileFormat::Yaml => "yaml",
    };
    RailosDownloadNames {
        railway: result
            .railway
            .as_ref()
            .map(|railway| format!("{}.railway.{ext}", base_name(&railway.name))),
        timetable: result
            .timetable
            .as_ref()
            .map(|timetable| format!("{}.timetable.{ext}", base_name(&timetable.name))),
    }
}

/// Encodes a timetable as a RailOS `.ttb` file with Windows-1252 bytes and a safe filename.
pub fn prepare_railos_export(timetable: &Timetable) -> RailosExport {
    let written = write_railos_timetable(timetable);
    let mut warnings = written.warnings;
    let title = timetable.title.as_deref().unwrap_or_default();
    let safe = file_safe(title);
    let name = if safe.is_empty() {
        "timetable"
    } else {
        safe.as_str()
    };
    // why: RailOS has no title field outside the file name.
    if !title.is_empty() && name != title {
        warnings.insert(
            0,
            format!("The title \"{title}\" was written as \"{name}\"."),
        );
    }
    RailosExport {
        file_name: format!("{name}.ttb"),
        bytes: encode_railos_text(&written.text),
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rail_core::timetable::SERIALIZED_TIMETABLE_VERSION;

    fn test_data_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("test-data")
            .join(name)
    }

    fn minimal_timetable(title: Option<&str>) -> Timetable {
        Timetable {
            version: SERIALIZED_TIMETABLE_VERSION,
            title: title.map(str::to_owned),
            start_time: 8.0 * 3600.0,
            services: Vec::new(),
            comments: Vec::new(),
        }
    }

    #[test]
    fn recognizes_railos_and_image_extensions_case_insensitively() {
        assert!(is_railos_path(Path::new("Lea Valley.rly")));
        assert!(is_railos_path(Path::new("TIMETABLE.TTB")));
        assert!(!is_railos_path(Path::new("map.json")));
        assert!(!is_railos_path(Path::new("rly")));

        for name in ["a.bmp", "b.GIF", "c.jpeg", "d.JPG", "e.Png"] {
            assert!(is_railos_image_path(Path::new(name)), "{name}");
        }
        assert!(!is_railos_image_path(Path::new("a.webp")));
        assert!(!is_railos_image_path(Path::new("a.rly")));
    }

    #[test]
    fn rejects_invalid_file_sets() {
        let empty = convert_railos_files(&[]);
        assert_eq!(
            empty.unwrap_err(),
            "Pick one .rly railway, one .ttb timetable, or one of each."
        );

        let stray = convert_railos_files(&[RailosSourceFile {
            name: "notes.txt".to_owned(),
            bytes: Vec::new(),
        }]);
        assert_eq!(
            stray.unwrap_err(),
            "notes.txt is not a RailOS file \u{2014} pick a .rly railway and/or a .ttb timetable."
        );

        let two_rly = convert_railos_files(&[
            RailosSourceFile {
                name: "a.rly".to_owned(),
                bytes: Vec::new(),
            },
            RailosSourceFile {
                name: "b.rly".to_owned(),
                bytes: Vec::new(),
            },
        ]);
        assert_eq!(
            two_rly.unwrap_err(),
            "Pick one .rly railway, one .ttb timetable, or one of each."
        );

        let two_ttb = convert_railos_files(&[
            RailosSourceFile {
                name: "a.ttb".to_owned(),
                bytes: Vec::new(),
            },
            RailosSourceFile {
                name: "b.ttb".to_owned(),
                bytes: Vec::new(),
            },
        ]);
        assert_eq!(
            two_ttb.unwrap_err(),
            "Pick one .rly railway, one .ttb timetable, or one of each."
        );

        let images_only = convert_railos_files(&[RailosSourceFile {
            name: "map.png".to_owned(),
            bytes: Vec::new(),
        }]);
        assert_eq!(
            images_only.unwrap_err(),
            "Pick the .rly railway that uses these pictures along with them."
        );
    }

    #[test]
    fn converts_lea_valley_rly_only() {
        let files = read_railos_source_files(&[test_data_path("Lea Valley.rly")]).unwrap();
        let imported = convert_railos_files(&files).unwrap();
        let railway = imported.railway.as_ref().unwrap();
        assert_eq!(railway.name, "Lea Valley.rly");
        assert!(railway.summary.contains("track element"));
        assert!(railway.summary.contains("other element"));
        assert!(railway.summary.contains("label"));
        assert!(imported.timetable.is_none());

        let json_names = railos_download_names(&imported, DocumentFileFormat::Json);
        assert_eq!(
            json_names,
            RailosDownloadNames {
                railway: Some("Lea Valley.railway.json".to_owned()),
                timetable: None,
            }
        );
        let yaml_names = railos_download_names(&imported, DocumentFileFormat::Yaml);
        assert_eq!(
            yaml_names,
            RailosDownloadNames {
                railway: Some("Lea Valley.railway.yaml".to_owned()),
                timetable: None,
            }
        );
    }

    #[test]
    fn converts_lea_valley_ttb_only() {
        let files =
            read_railos_source_files(&[test_data_path("Lea Valley Lines 2022.ttb")]).unwrap();
        let imported = convert_railos_files(&files).unwrap();
        assert!(imported.railway.is_none());
        let timetable = imported.timetable.as_ref().unwrap();
        assert_eq!(timetable.name, "Lea Valley Lines 2022.ttb");
        assert_eq!(
            timetable.timetable.title.as_deref(),
            Some("Lea Valley Lines 2022")
        );
        assert!(!timetable.timetable.services.is_empty());
        assert!(timetable.summary.ends_with("services"));

        let names = railos_download_names(&imported, DocumentFileFormat::Json);
        assert_eq!(
            names,
            RailosDownloadNames {
                railway: None,
                timetable: Some("Lea Valley Lines 2022.timetable.json".to_owned()),
            }
        );
    }

    #[test]
    fn converts_rly_ttb_and_image_together() {
        let mut files = read_railos_source_files(&[
            test_data_path("Lea Valley.rly"),
            test_data_path("Lea Valley Lines 2022.ttb"),
        ])
        .unwrap();
        files.push(RailosSourceFile {
            name: "unused.png".to_owned(),
            bytes: vec![0x89, b'P', b'N', b'G'],
        });
        let imported = convert_railos_files(&files).unwrap();
        assert!(imported.railway.is_some());
        assert!(imported.timetable.is_some());
        let names = railos_download_names(&imported, DocumentFileFormat::Yaml);
        assert_eq!(
            names,
            RailosDownloadNames {
                railway: Some("Lea Valley.railway.yaml".to_owned()),
                timetable: Some("Lea Valley Lines 2022.timetable.yaml".to_owned()),
            }
        );
    }

    #[test]
    fn exports_timetable_and_warns_when_title_is_sanitized() {
        let no_services = "The file has no services, and RailOS needs at least one to open it.";

        let plain = prepare_railos_export(&minimal_timetable(Some("Morning Peak")));
        assert_eq!(plain.file_name, "Morning Peak.ttb");
        assert_eq!(plain.warnings, vec![no_services]);
        assert!(!plain.bytes.is_empty());

        let unnamed = prepare_railos_export(&minimal_timetable(None));
        assert_eq!(unnamed.file_name, "timetable.ttb");
        assert_eq!(unnamed.warnings, vec![no_services]);

        let unsafe_title = prepare_railos_export(&minimal_timetable(Some("AM/PM: 1?")));
        assert_eq!(unsafe_title.file_name, "AM-PM- 1-.ttb");
        assert_eq!(
            unsafe_title.warnings.first().map(String::as_str),
            Some("The title \"AM/PM: 1?\" was written as \"AM-PM- 1-\".")
        );

        let blank_title = prepare_railos_export(&minimal_timetable(Some(" ... ")));
        assert_eq!(blank_title.file_name, "timetable.ttb");
        assert_eq!(
            blank_title.warnings.first().map(String::as_str),
            Some("The title \" ... \" was written as \"timetable\".")
        );
    }

    #[test]
    fn read_railos_source_files_rejects_directories() {
        let err = read_railos_source_files(&[test_data_path("")]).unwrap_err();
        assert!(err.contains("The file could not be read."));
    }

    #[test]
    fn import_notice_omits_empty_warnings() {
        let empty = RailosImport {
            railway: None,
            timetable: None,
            warnings: Vec::new(),
        };
        assert!(ImportNotice::from_import(&empty).is_none());
        assert!(ImportNotice::from_export("a.ttb", Vec::new()).is_none());

        let notice = ImportNotice::from_export("a.ttb", vec!["one".to_owned()]).unwrap();
        assert!(notice.exported);
        assert!(!notice.expanded);
        assert_eq!(notice.file_names, vec!["a.ttb"]);
    }
}
