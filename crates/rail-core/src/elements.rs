//! What stands on the map besides track: labels, named blocks and parapets.

use serde::{Deserialize, Serialize};

use crate::enums::ParapetType;
use crate::map::TextId;

/// why: a save that leaves an optional field out is fine, but `null` in it is not.
pub(crate) fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

// why: the field order here is the order the file is written in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", expecting = "a font")]
pub struct Font {
    pub family: String,
    pub point_size: f64,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub bold: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub italic: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub underline: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub strikethrough: Option<bool>,
    /// why: a CSS hex fill; the renderer uses the foreground colour when this is absent.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub color: Option<String>,
}

impl Font {
    pub fn new(family: impl Into<String>, point_size: f64) -> Self {
        Self {
            family: family.into(),
            point_size,
            bold: None,
            italic: None,
            underline: None,
            strikethrough: None,
            color: None,
        }
    }
}

const DEFAULT_FONT_SIZE: f64 = 12.0;

/// A label. Several elements can share one.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    x: f64,
    y: f64,
    editable_x: f64,
    editable_y: f64,
    font_size: f64,
    readable_text: String,
    font: Font,
}

impl Text {
    pub fn new(x: f64, y: f64, readable_text: impl Into<String>, font: Font) -> Self {
        Self {
            x,
            y,
            editable_x: x + DEFAULT_FONT_SIZE,
            editable_y: y + DEFAULT_FONT_SIZE,
            font_size: DEFAULT_FONT_SIZE,
            readable_text: readable_text.into(),
            font,
        }
    }

    pub fn location_x(&self) -> f64 {
        self.x
    }

    pub fn location_y(&self) -> f64 {
        self.y
    }

    pub fn editable_x(&self) -> f64 {
        self.editable_x
    }

    pub fn editable_y(&self) -> f64 {
        self.editable_y
    }

    pub fn font_size(&self) -> f64 {
        self.font_size
    }

    pub fn readable_text(&self) -> &str {
        &self.readable_text
    }

    pub fn font(&self) -> &Font {
        &self.font
    }

    pub fn set_location_x(&mut self, x: f64) {
        self.x = x;
    }

    pub fn set_location_y(&mut self, y: f64) {
        self.y = y;
    }

    pub fn set_editable_x(&mut self, x: f64) {
        self.editable_x = x;
    }

    pub fn set_editable_y(&mut self, y: f64) {
        self.editable_y = y;
    }

    pub fn set_font_size(&mut self, size: f64) {
        self.font_size = size;
    }

    pub fn set_readable_text(&mut self, text: impl Into<String>) {
        self.readable_text = text.into();
    }

    pub fn set_font(&mut self, font: Font) {
        self.font = font;
    }

    /// Moves the label and the box it is picked up by.
    pub fn move_to(&mut self, x: f64, y: f64) {
        self.x = x;
        self.y = y;
        self.editable_x = x + self.font_size;
        self.editable_y = y + self.font_size;
    }
}

/// why: drawn as a blue block and, unlike a concourse, it has to be named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedLocation {
    pub x: i32,
    pub y: i32,
    pub text: Option<TextId>,
}

/// why: drawn as a red block, the same role as a platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Concourse {
    pub x: i32,
    pub y: i32,
    pub text: Option<TextId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parapet {
    pub x: i32,
    pub y: i32,
    pub parapet_type: ParapetType,
}
