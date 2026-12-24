//! The shape of a railway file.

use serde::{Deserialize, Serialize};

use super::home_view::HomeView;
use super::pictures::SerializedPictures;
use crate::elements::{Font, present};
use crate::enums::ParapetType;
use crate::track::{PreferredDirection, TrackData};

/// why: bump when the on-disk shape changes in a way old readers cannot load.
pub const SERIALIZED_MAP_VERSION: u32 = 1;

/// why: wider than a link, so a pair no link can name is read and then dropped
/// like any other that cannot be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(expecting = "a preferred direction")]
pub struct SerializedDirection {
    pub entry: i64,
    pub exit: i64,
}

impl From<PreferredDirection> for SerializedDirection {
    fn from(pair: PreferredDirection) -> Self {
        Self {
            entry: pair.entry.into(),
            exit: pair.exit.into(),
        }
    }
}

// why: the field order here is the order the file is written in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", expecting = "a track")]
pub struct SerializedTrack {
    pub data: TrackData,
    pub x: i32,
    pub y: i32,
    pub main_speed: f64,
    pub main_length: f64,
    /// why: -1 is the track's unset sentinel for a kind with no secondary path.
    pub secondary_speed: f64,
    pub secondary_length: f64,
    /// why: grid coordinates of the partner, and only once the two linked tracks are wired.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub linked_to: Option<[f64; 2]>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub preferred_directions: Option<Vec<SerializedDirection>>,
    /// why: index into `SerializedMap::texts`, so several elements can share one label.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub text_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", expecting = "a named element")]
pub struct SerializedNamedElement {
    pub x: i32,
    pub y: i32,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub text_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(expecting = "a parapet")]
pub struct SerializedParapet {
    #[serde(rename = "type")]
    pub parapet_type: ParapetType,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", expecting = "a text")]
pub struct SerializedText {
    pub x: f64,
    pub y: f64,
    pub readable_text: String,
    pub font: Font,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", expecting = "a railway")]
pub struct SerializedMap {
    pub version: u32,
    pub image_size: f64,
    pub tracks: Vec<SerializedTrack>,
    pub named_locations: Vec<SerializedNamedElement>,
    pub concourses: Vec<SerializedNamedElement>,
    pub parapets: Vec<SerializedParapet>,
    pub texts: Vec<SerializedText>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub home: Option<HomeView>,
    /// why: left out when there are none, so a railway without pictures is the file it always was.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub pictures: Option<SerializedPictures>,
}

impl SerializedMap {
    /// why: pictures can be 10 MB, and neither the simulation nor a save's other documents need them.
    pub fn without_pictures(mut self) -> Self {
        self.pictures = None;
        self
    }
}
