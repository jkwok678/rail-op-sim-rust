//! What a track piece is called, for tooltips.

use rail_core::js;
use rail_core::track::{Track, TrackKind, aspect_to_label};

#[derive(Debug, Clone, PartialEq)]
pub struct TrackInfo {
    pub kind_label: &'static str,
    pub subtype_code: &'static str,
    pub main_speed: f64,
    pub main_length: f64,
    pub secondary_speed: Option<f64>,
    pub secondary_length: Option<f64>,
    pub aspect_label: Option<String>,
}

pub fn build_track_info(track: &Track) -> TrackInfo {
    // why: a switch, crossover or flyover has a second path; the main pair alone would read as the whole track.
    let secondary = track.kind().has_secondary_path();
    TrackInfo {
        kind_label: track.kind().short_label(),
        subtype_code: track.subtype().code(),
        main_speed: track.main_speed,
        main_length: track.main_length,
        secondary_speed: secondary.then(|| track.secondary_speed()),
        secondary_length: secondary.then(|| track.secondary_length()),
        // why: two signals of the same subtype differ only by aspect.
        aspect_label: track
            .aspect()
            .filter(|_| track.kind() == TrackKind::Signal)
            .map(aspect_to_label),
    }
}

pub fn track_title(info: &TrackInfo) -> String {
    let title = format!("{} · {}", info.kind_label, info.subtype_code);
    match &info.aspect_label {
        Some(aspect) => format!("{title} · {aspect}"),
        None => title,
    }
}

impl TrackInfo {
    /// The tooltip's second line, with where the piece is.
    pub fn main_line(&self, gx: i32, gy: i32) -> String {
        let main = if self.secondary_speed.is_some() {
            "Main "
        } else {
            ""
        };
        format!(
            "({gx}, {gy}) · {main}{} km/h · {} m",
            js::number_to_string(self.main_speed),
            js::number_to_string(self.main_length)
        )
    }

    pub fn secondary_line(&self) -> Option<String> {
        let (speed, length) = (self.secondary_speed?, self.secondary_length?);
        Some(format!(
            "Secondary {} km/h · {} m",
            js::number_to_string(speed),
            js::number_to_string(length)
        ))
    }
}

/// why: indexed by link number, which counts the 3×3 neighbourhood row by row from the top left.
const LINK_NAMES: [&str; 9] = [
    "up-left",
    "up",
    "up-right",
    "left",
    "centre",
    "right",
    "down-left",
    "down",
    "down-right",
];

fn link_name(link: u8) -> &'static str {
    LINK_NAMES
        .get(usize::from(link))
        .copied()
        .unwrap_or("undefined")
}

pub fn direction_label(track: &Track) -> String {
    let mut shown = Vec::new();
    for pair in track.preferred_directions() {
        // why: a two-way route is stored as two pairs, and the second would only repeat the first backwards.
        let repeated = shown
            .iter()
            .any(|p: &&rail_core::track::PreferredDirection| {
                p.entry == pair.exit && p.exit == pair.entry
            });
        if !repeated {
            shown.push(pair);
        }
    }
    if shown.is_empty() {
        return "Not set".to_owned();
    }
    let written: Vec<String> = shown
        .into_iter()
        .map(|pair| {
            let arrow = if track.is_direction_mirrored(*pair) {
                "↔"
            } else {
                "→"
            };
            format!("{} {arrow} {}", link_name(pair.entry), link_name(pair.exit))
        })
        .collect();
    written.join(", ")
}

#[cfg(test)]
mod tests;
