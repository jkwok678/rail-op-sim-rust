//! Placing optional image files referenced by a RailOS `.rly`.

use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};

use crate::map::RailMap;
use crate::map::picture_size::PICTURE_PIXELS_PER_CELL;
use crate::map::pictures::{PictureImage, create_picture_image};

/// why: in RailOS pixels, to the top left corner. The file has the name of the image and not its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RlyPicture {
    pub file: String,
    pub h: i64,
    pub v: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailosImageFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

fn without_folder(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// Composes the common Latin NFD base+combining pairs produced by macOS file names.
fn compose_latin_pair(base: char, mark: char) -> Option<char> {
    Some(match (base, mark) {
        // Grave (\u{0300})
        ('A', '\u{0300}') => 'À',
        ('E', '\u{0300}') => 'È',
        ('I', '\u{0300}') => 'Ì',
        ('O', '\u{0300}') => 'Ò',
        ('U', '\u{0300}') => 'Ù',
        ('a', '\u{0300}') => 'à',
        ('e', '\u{0300}') => 'è',
        ('i', '\u{0300}') => 'ì',
        ('o', '\u{0300}') => 'ò',
        ('u', '\u{0300}') => 'ù',
        // Acute (\u{0301})
        ('A', '\u{0301}') => 'Á',
        ('C', '\u{0301}') => 'Ć',
        ('E', '\u{0301}') => 'É',
        ('I', '\u{0301}') => 'Í',
        ('L', '\u{0301}') => 'Ĺ',
        ('N', '\u{0301}') => 'Ń',
        ('O', '\u{0301}') => 'Ó',
        ('R', '\u{0301}') => 'Ŕ',
        ('S', '\u{0301}') => 'Ś',
        ('U', '\u{0301}') => 'Ú',
        ('Y', '\u{0301}') => 'Ý',
        ('Z', '\u{0301}') => 'Ź',
        ('a', '\u{0301}') => 'á',
        ('c', '\u{0301}') => 'ć',
        ('e', '\u{0301}') => 'é',
        ('i', '\u{0301}') => 'í',
        ('l', '\u{0301}') => 'ĺ',
        ('n', '\u{0301}') => 'ń',
        ('o', '\u{0301}') => 'ó',
        ('r', '\u{0301}') => 'ŕ',
        ('s', '\u{0301}') => 'ś',
        ('u', '\u{0301}') => 'ú',
        ('y', '\u{0301}') => 'ý',
        ('z', '\u{0301}') => 'ź',
        // Circumflex (\u{0302})
        ('A', '\u{0302}') => 'Â',
        ('E', '\u{0302}') => 'Ê',
        ('I', '\u{0302}') => 'Î',
        ('O', '\u{0302}') => 'Ô',
        ('U', '\u{0302}') => 'Û',
        ('a', '\u{0302}') => 'â',
        ('e', '\u{0302}') => 'ê',
        ('i', '\u{0302}') => 'î',
        ('o', '\u{0302}') => 'ô',
        ('u', '\u{0302}') => 'û',
        // Tilde (\u{0303})
        ('A', '\u{0303}') => 'Ã',
        ('N', '\u{0303}') => 'Ñ',
        ('O', '\u{0303}') => 'Õ',
        ('a', '\u{0303}') => 'ã',
        ('n', '\u{0303}') => 'ñ',
        ('o', '\u{0303}') => 'õ',
        // Diaeresis (\u{0308})
        ('A', '\u{0308}') => 'Ä',
        ('E', '\u{0308}') => 'Ë',
        ('I', '\u{0308}') => 'Ï',
        ('O', '\u{0308}') => 'Ö',
        ('U', '\u{0308}') => 'Ü',
        ('Y', '\u{0308}') => 'Ÿ',
        ('a', '\u{0308}') => 'ä',
        ('e', '\u{0308}') => 'ë',
        ('i', '\u{0308}') => 'ï',
        ('o', '\u{0308}') => 'ö',
        ('u', '\u{0308}') => 'ü',
        ('y', '\u{0308}') => 'ÿ',
        // Ring above (\u{030a})
        ('A', '\u{030a}') => 'Å',
        ('a', '\u{030a}') => 'å',
        // Caron (\u{030c})
        ('C', '\u{030c}') => 'Č',
        ('D', '\u{030c}') => 'Ď',
        ('E', '\u{030c}') => 'Ě',
        ('N', '\u{030c}') => 'Ň',
        ('R', '\u{030c}') => 'Ř',
        ('S', '\u{030c}') => 'Š',
        ('T', '\u{030c}') => 'Ť',
        ('Z', '\u{030c}') => 'Ž',
        ('c', '\u{030c}') => 'č',
        ('d', '\u{030c}') => 'ď',
        ('e', '\u{030c}') => 'ě',
        ('n', '\u{030c}') => 'ň',
        ('r', '\u{030c}') => 'ř',
        ('s', '\u{030c}') => 'š',
        ('t', '\u{030c}') => 'ť',
        ('z', '\u{030c}') => 'ž',
        // Cedilla (\u{0327})
        ('C', '\u{0327}') => 'Ç',
        ('c', '\u{0327}') => 'ç',
        _ => return None,
    })
}

/// why: Windows ignores capitals in a file name, and a Mac may keep an accent apart from its letter.
fn file_key(name: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for ch in without_folder(name).chars() {
        if let Some(p) = prev
            && let Some(composed) = compose_latin_pair(p, ch)
        {
            prev = Some(composed);
            continue;
        }
        if let Some(p) = prev.replace(ch) {
            out.extend(p.to_lowercase());
        }
    }
    if let Some(p) = prev {
        out.extend(p.to_lowercase());
    }
    out
}

fn listed<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    names
        .into_iter()
        .map(|name| format!("“{name}”"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// why: a missing or refused image must not stop the railway, so each comes back as a warning.
pub(super) fn place_railos_pictures(
    map: &mut RailMap,
    pictures: &[RlyPicture],
    files: &[RailosImageFile],
) -> Vec<String> {
    let mut picked: IndexMap<String, &RailosImageFile> = IndexMap::new();
    for file in files {
        picked.insert(file_key(&file.name), file);
    }
    let mut images: IndexMap<String, Arc<PictureImage>> = IndexMap::new();
    let mut left_out: IndexMap<String, &str> = IndexMap::new();
    let mut warnings = Vec::new();

    let scale = PICTURE_PIXELS_PER_CELL;
    for pic in pictures {
        let key = file_key(&pic.file);
        if left_out.contains_key(&key) {
            continue;
        }
        let Some(&file) = picked.get(&key) else {
            left_out.insert(key, without_folder(&pic.file));
            continue;
        };
        let image = match images.get(&key) {
            Some(existing) => Arc::clone(existing),
            None => match create_picture_image(&file.name, &file.bytes) {
                Ok(created) => Arc::new(created),
                Err(err) => {
                    left_out.insert(key, without_folder(&pic.file));
                    warnings.push(err.0);
                    continue;
                }
            },
        };
        // why: pixels count from the corner of a cell and down, and a position on the map from the middle of one and up.
        let x = pic.h as f64 / scale - 0.5;
        let y = 0.5 - pic.v as f64 / scale;
        if let Err(err) = map.add_picture(Arc::clone(&image), x, y) {
            left_out.insert(key, without_folder(&pic.file));
            warnings.push(err.0);
            continue;
        }
        images.insert(key, image);
    }

    if !left_out.is_empty() {
        warnings.push(format!(
            "Pictures left out: {}. To include them, import again and pick all the image files along with the railway.",
            listed(left_out.values().copied())
        ));
    }
    let unused_keys: IndexSet<&str> = images.keys().map(String::as_str).collect();
    let unused: Vec<&str> = files
        .iter()
        .filter(|file| {
            let key = file_key(&file.name);
            !unused_keys.contains(key.as_str()) && !left_out.contains_key(&key)
        })
        .map(|file| file.name.as_str())
        .collect();
    if !unused.is_empty() {
        warnings.push(format!(
            "Image files this railway does not use: {}.",
            listed(unused)
        ));
    }
    warnings
}
