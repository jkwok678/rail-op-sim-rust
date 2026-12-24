//! Checking a railway file, listing what is wrong with it.

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::home_view::HomeView;
use super::load::InvalidMapError;
use super::pictures::{
    PictureImage, SerializedPicturePlace, SerializedPictures, picture_problem,
    picture_total_problem,
};
use super::serialized::{
    SERIALIZED_MAP_VERSION, SerializedMap, SerializedNamedElement, SerializedParapet,
    SerializedText, SerializedTrack,
};
use crate::js;
use crate::track::{Subtype, TrackKind};
use crate::yaml;

/// why: a broken file can have thousands of bad tracks; the first few say enough.
const MAX_LISTED_ISSUES: usize = 3;

/// why: the parsers quote what they could not read, line breaks and all.
fn one_line(message: &str) -> String {
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn as_javascript_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.as_f64().map_or_else(String::new, js::number_to_string),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(as_javascript_string)
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// Makes a whole number that has a decimal point, or is `-0`, a plain integer.
fn whole_number(value: &mut Value) {
    if let Some(n) = value.as_f64()
        && value.is_f64()
        && n.fract() == 0.0
        && n.abs() <= f64::from(u32::MAX)
    {
        *value = Value::from(n as i64);
    }
}

fn each(value: Option<&mut Value>) -> impl Iterator<Item = (usize, &mut Map<String, Value>)> {
    value
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, item)| Some((i, item.as_object_mut()?)))
}

fn whole_fields(object: &mut Map<String, Value>, keys: &[&str]) {
    for key in keys {
        if let Some(value) = object.get_mut(*key) {
            whole_number(value);
        }
    }
}

/// why: the web app has one kind of number, so `34.0` is as good a cell as `34`.
fn read_whole_numbers(file: &mut Map<String, Value>, problems: &mut Vec<String>) {
    for list in ["tracks", "namedLocations", "concourses", "parapets"] {
        for (i, element) in each(file.get_mut(list)) {
            for key in ["x", "y"] {
                let Some(value) = element.get_mut(key) else {
                    continue;
                };
                let Some(n) = value.as_f64() else {
                    continue;
                };
                if n.fract() == 0.0 && n >= f64::from(i32::MIN) && n <= f64::from(i32::MAX) {
                    whole_number(value);
                } else {
                    problems.push(format!(
                        "{list}.{i}.{key}: A cell must be a whole number from {} to {}, not {}.",
                        i32::MIN,
                        i32::MAX,
                        js::number_to_string(n)
                    ));
                    // why: already reported, so the reading that follows must not report it again.
                    *value = Value::from(0);
                }
            }
            whole_fields(element, &["textIndex"]);
            if let Some(data) = element.get_mut("data").and_then(Value::as_object_mut) {
                whole_fields(data, &["aspect"]);
            }
            for (_, pair) in each(element.get_mut("preferredDirections")) {
                whole_fields(pair, &["entry", "exit"]);
            }
        }
    }
    if let Some(pictures) = file.get_mut("pictures").and_then(Value::as_object_mut) {
        for (_, place) in each(pictures.get_mut("places")) {
            whole_fields(place, &["image"]);
        }
    }
}

/// What is wrong with a track's `data`, as the reader's own message cannot say
/// which of its fields it was.
fn track_data_problem(data: &Value) -> Option<(&'static str, String)> {
    let data = data.as_object()?;
    let kind = data.get("kind").and_then(Value::as_str);
    let Some(kind) = kind.and_then(|k| k.parse::<TrackKind>().ok()) else {
        let found = data
            .get("kind")
            .map_or("undefined".to_owned(), as_javascript_string);
        return Some(("kind", format!("Unknown track kind: {found}")));
    };
    let subtype = data.get("subtype").and_then(Value::as_str);
    if let Some(Err(error)) = subtype.map(|s| Subtype::of(kind, s)) {
        return Some(("subtype", error.to_string()));
    }
    let wrong = |key: &str, fits: fn(&Value) -> bool| data.get(key).is_some_and(|v| !fits(v));
    for key in ["platform1", "platform2", "levelCrossing"] {
        if wrong(key, Value::is_boolean) {
            return Some((key, "Expected true or false.".to_owned()));
        }
    }
    wrong("aspect", Value::is_i64).then(|| ("aspect", "Expected a whole number.".to_owned()))
}

fn read<T: DeserializeOwned>(value: &Value, path: &str, problems: &mut Vec<String>) -> Option<T> {
    match serde_path_to_error::deserialize(value) {
        Ok(read) => Some(read),
        Err(error) => {
            let inner = error.path().to_string();
            let mut field = if inner == "." {
                path.to_owned()
            } else {
                format!("{path}.{inner}")
            };
            let mut message = one_line(&error.into_inner().to_string());
            if (inner == "data" || inner.starts_with("data."))
                && let Some((name, found)) = value.get("data").and_then(track_data_problem)
            {
                field = format!("{path}.data.{name}");
                message = found;
            }
            problems.push(format!("{field}: {message}"));
            None
        }
    }
}

fn field<T: DeserializeOwned>(
    object: &Map<String, Value>,
    path: &str,
    key: &str,
    problems: &mut Vec<String>,
) -> Option<T> {
    let path = format!("{path}{key}");
    match object.get(key) {
        Some(value) => read(value, &path, problems),
        None => {
            problems.push(format!("{path}: missing field"));
            None
        }
    }
}

/// why: each entry is read on its own, so that one bad entry does not hide the next.
fn list<T: DeserializeOwned>(
    object: &Map<String, Value>,
    path: &str,
    key: &str,
    problems: &mut Vec<String>,
) -> Vec<T> {
    let path = format!("{path}{key}");
    match object.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| read(item, &format!("{path}.{i}"), problems))
            .collect(),
        Some(_) => {
            problems.push(format!("{path}: Expected a list."));
            Vec::new()
        }
        None => {
            problems.push(format!("{path}: missing field"));
            Vec::new()
        }
    }
}

fn read_home(file: &Map<String, Value>, problems: &mut Vec<String>) -> Option<HomeView> {
    let home: HomeView = read(file.get("home")?, "home", problems)?;
    if !(home.left < home.right && home.bottom < home.top) {
        problems.push("home: The home view has no area.".to_owned());
    }
    Some(home)
}

fn read_pictures(
    file: &Map<String, Value>,
    problems: &mut Vec<String>,
) -> Option<SerializedPictures> {
    let value = file.get("pictures")?;
    let Some(object) = value.as_object() else {
        problems.push("pictures: Expected a map of images and places.".to_owned());
        return None;
    };
    let before = problems.len();
    let images: Vec<Arc<PictureImage>> = list(object, "pictures.", "images", problems);
    let all_read = problems.len() == before;
    for (i, image) in images.iter().enumerate() {
        if let Some(message) = picture_problem(image) {
            problems.push(format!("pictures.images.{i}: {message}"));
        }
    }
    if let Some(message) = picture_total_problem(images.iter().map(Arc::as_ref)) {
        problems.push(format!("pictures: {message}"));
    }
    let places: Vec<SerializedPicturePlace> = list(object, "pictures.", "places", problems);
    for (i, place) in places.iter().enumerate() {
        if all_read && place.image >= images.len() {
            problems.push(format!(
                "pictures.places.{i}.image: There is no such image."
            ));
        }
    }
    Some(SerializedPictures { images, places })
}

impl SerializedMap {
    /// Reads the text of a railway file and checks all that loading relies on.
    pub fn parse(text: &str) -> Result<Self, InvalidMapError> {
        let value: Value =
            yaml::from_str(text).map_err(|error| InvalidMapError(one_line(&error.to_string())))?;
        Self::check(value)
    }

    fn check(value: Value) -> Result<Self, InvalidMapError> {
        // why: the version is checked first so an old or foreign file gets one clear message, not a list of every field that moved.
        let Value::Object(mut file) = value else {
            return Err(InvalidMapError(
                "File is not a valid map (not an object).".to_owned(),
            ));
        };
        let version = file.get("version");
        if version.and_then(Value::as_f64) != Some(f64::from(SERIALIZED_MAP_VERSION)) {
            let found = version.map_or("undefined".to_owned(), as_javascript_string);
            return Err(InvalidMapError(format!(
                "Unsupported map version: {found} (expected {SERIALIZED_MAP_VERSION})."
            )));
        }

        let mut problems = Vec::new();
        read_whole_numbers(&mut file, &mut problems);
        let p = &mut problems;
        let image_size: Option<f64> = field(&file, "", "imageSize", p);
        let tracks: Vec<SerializedTrack> = list(&file, "", "tracks", p);
        let named_locations: Vec<SerializedNamedElement> = list(&file, "", "namedLocations", p);
        let concourses: Vec<SerializedNamedElement> = list(&file, "", "concourses", p);
        let parapets: Vec<SerializedParapet> = list(&file, "", "parapets", p);
        let texts: Vec<SerializedText> = list(&file, "", "texts", p);
        let home = read_home(&file, p);
        let pictures = read_pictures(&file, p);

        match image_size {
            Some(image_size) if problems.is_empty() => Ok(Self {
                version: SERIALIZED_MAP_VERSION,
                image_size,
                tracks,
                named_locations,
                concourses,
                parapets,
                texts,
                home,
                pictures,
            }),
            _ => {
                let more = problems.len().saturating_sub(MAX_LISTED_ISSUES);
                problems.truncate(MAX_LISTED_ISSUES);
                if more > 0 {
                    problems.push(format!("…and {more} more"));
                }
                Err(InvalidMapError(format!(
                    "File is not a valid map. {}",
                    problems.join("; ")
                )))
            }
        }
    }
}
