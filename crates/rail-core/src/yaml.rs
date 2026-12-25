//! Reading and writing YAML as the web app does.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_path_to_error::{Segment, Track};
use serde_saphyr::options::MergeKeyPolicy;

mod whole;

#[derive(Debug, thiserror::Error)]
pub enum YamlError {
    #[error("File is not valid YAML. {0}")]
    Syntax(String),
    /// The text is YAML, but not what was asked for. `path` is empty at the top.
    #[error("{}{}{message}", path, if path.is_empty() { "" } else { ": " })]
    Field { path: String, message: String },
    #[error("Could not write YAML. {0}")]
    Write(String),
}

fn read_options() -> serde_saphyr::Options {
    serde_saphyr::options! {
        with_snippet: false,
        // why: the web app reads YAML 1.2, where `yes` is a word and `<<` an ordinary key.
        strict_booleans: true,
        merge_keys: MergeKeyPolicy::AsOrdinary,
        allow_numeric_underscores: false,
        // why: the web app writes a string that begins with one as it is.
        bom_inside_document_as_content: true,
        // why: the defaults would refuse a large railway, which the web app opens.
        // Aliases keep their own limits, which still stop an alias bomb.
        budget: serde_saphyr::budget! {
            max_events: 20_000_000,
            max_nodes: 10_000_000,
        },
    }
}

/// Reads one YAML document.
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, YamlError> {
    let mut track = Track::new();
    serde_saphyr::with_deserializer_from_str_with_options(text, read_options(), |reader| {
        T::deserialize(serde_path_to_error::Deserializer::new(reader, &mut track))
    })
    .map_err(|error| {
        let message = error.to_string();
        // why: the same error type covers both, and only reading the text again tells them apart.
        match serde_saphyr::from_str_with_options::<serde::de::IgnoredAny>(text, read_options()) {
            Ok(_) => YamlError::Field {
                path: dotted(&track.path()),
                message,
            },
            Err(_) => YamlError::Syntax(message),
        }
    })
}

/// `tracks.3.mainSpeed`, as the web app names a field.
fn dotted(path: &serde_path_to_error::Path) -> String {
    let parts: Vec<String> = path
        .iter()
        .filter_map(|segment| match segment {
            Segment::Seq { index } => Some(index.to_string()),
            Segment::Map { key } => Some(key.clone()),
            Segment::Enum { .. } | Segment::Unknown => None,
        })
        .collect();
    parts.join(".")
}

/// Writes one YAML document, laid out as the web app lays out its saves.
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> Result<String, YamlError> {
    let options = serde_saphyr::ser_options! {
        compact_list_indent: false,
        // why: YAML 1.1 quoting would write every `y` as `"y"`, and nothing here reads 1.1.
        yaml_12: true,
        no_lang_directive: true,
        // why: the web app never folds a long line.
        prefer_block_scalars: false,
    };
    serde_saphyr::to_string_with_options(&whole::Whole(value), options)
        .map_err(|error| YamlError::Write(error.to_string()))
}

#[cfg(test)]
mod tests;
