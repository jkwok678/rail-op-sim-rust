//! What is remembered between runs: the theme and how operate mode is shown.

use std::{
    fs,
    io::{self, Write as _},
    path::Path,
};

use rail_session::documents::DocumentFileFormat;
use serde_json::{Map, Value};

/// why: far past what the file holds, so only a file that is not ours is refused.
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Follow the system theme",
            Self::Light => "Light theme",
            Self::Dark => "Dark theme",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// A display switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    TrackInfo,
    TrainInfo,
    TrainTimetable,
    LongServiceRefs,
    SignalsOnRight,
    WarningSound,
    FlashWarnings,
    Grid,
    Directions,
    HeatmapRedHigh,
}

impl Toggle {
    pub const ALL: [Self; 10] = [
        Self::TrackInfo,
        Self::TrainInfo,
        Self::TrainTimetable,
        Self::LongServiceRefs,
        Self::SignalsOnRight,
        Self::WarningSound,
        Self::FlashWarnings,
        Self::Grid,
        Self::Directions,
        Self::HeatmapRedHigh,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TrackInfo => "Show track info",
            Self::TrainInfo => "Show train info",
            Self::TrainTimetable => "Show train timetable",
            Self::LongServiceRefs => "Long service references",
            Self::SignalsOnRight => "Signals on the right",
            Self::WarningSound => "Warning sound",
            Self::FlashWarnings => "Flashing warnings",
            Self::Grid => "Show grid",
            Self::Directions => "Show direction arrows",
            Self::HeatmapRedHigh => "Heatmaps: red is high",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::TrackInfo => "showTrackInfo",
            Self::TrainInfo => "showTrainInfo",
            Self::TrainTimetable => "showTrainTimetable",
            Self::LongServiceRefs => "showLongServiceRefs",
            Self::SignalsOnRight => "signalsOnRight",
            Self::WarningSound => "warningSound",
            Self::FlashWarnings => "flashWarnings",
            Self::Grid => "showGrid",
            Self::Directions => "showDirections",
            Self::HeatmapRedHigh => "heatmapRedHigh",
        }
    }

    fn default_on(self) -> bool {
        match self {
            Self::WarningSound | Self::FlashWarnings | Self::Grid => true,
            Self::TrackInfo
            | Self::TrainInfo
            | Self::TrainTimetable
            | Self::LongServiceRefs
            | Self::SignalsOnRight
            | Self::Directions
            | Self::HeatmapRedHigh => false,
        }
    }
}

fn format_key(format: DocumentFileFormat) -> &'static str {
    match format {
        DocumentFileFormat::Json => "json",
        DocumentFileFormat::Yaml => "yaml",
    }
}

fn format_from_key(key: &str) -> Option<DocumentFileFormat> {
    match key {
        "json" => Some(DocumentFileFormat::Json),
        "yaml" => Some(DocumentFileFormat::Yaml),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub save_format: DocumentFileFormat,
    pub show_track_info: bool,
    pub show_train_info: bool,
    pub show_train_timetable: bool,
    pub show_long_service_refs: bool,
    pub signals_on_right: bool,
    pub warning_sound: bool,
    pub flash_warnings: bool,
    pub show_grid: bool,
    pub show_directions: bool,
    pub heatmap_red_high: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self::from_object(&Map::new())
    }
}

impl Settings {
    /// why: each default stands in for its own value only, so one that is missing or damaged does not cost the others.
    fn from_object(stored: &Map<String, Value>) -> Self {
        let on = |toggle: Toggle| {
            stored
                .get(toggle.key())
                .and_then(Value::as_bool)
                .unwrap_or_else(|| toggle.default_on())
        };
        let theme = stored.get("theme").and_then(Value::as_str);
        let save_format = stored
            .get("saveFormat")
            .and_then(Value::as_str)
            .and_then(format_from_key)
            .unwrap_or(DocumentFileFormat::Yaml);
        Self {
            theme: ThemeChoice::ALL
                .into_iter()
                .find(|choice| Some(choice.key()) == theme)
                .unwrap_or_default(),
            save_format,
            show_track_info: on(Toggle::TrackInfo),
            show_train_info: on(Toggle::TrainInfo),
            show_train_timetable: on(Toggle::TrainTimetable),
            show_long_service_refs: on(Toggle::LongServiceRefs),
            signals_on_right: on(Toggle::SignalsOnRight),
            warning_sound: on(Toggle::WarningSound),
            flash_warnings: on(Toggle::FlashWarnings),
            show_grid: on(Toggle::Grid),
            show_directions: on(Toggle::Directions),
            heatmap_red_high: on(Toggle::HeatmapRedHigh),
        }
    }

    pub fn is_on(&self, toggle: Toggle) -> bool {
        match toggle {
            Toggle::TrackInfo => self.show_track_info,
            Toggle::TrainInfo => self.show_train_info,
            Toggle::TrainTimetable => self.show_train_timetable,
            Toggle::LongServiceRefs => self.show_long_service_refs,
            Toggle::SignalsOnRight => self.signals_on_right,
            Toggle::WarningSound => self.warning_sound,
            Toggle::FlashWarnings => self.flash_warnings,
            Toggle::Grid => self.show_grid,
            Toggle::Directions => self.show_directions,
            Toggle::HeatmapRedHigh => self.heatmap_red_high,
        }
    }

    pub fn flip(&mut self, toggle: Toggle) {
        let value = match toggle {
            Toggle::TrackInfo => &mut self.show_track_info,
            Toggle::TrainInfo => &mut self.show_train_info,
            Toggle::TrainTimetable => &mut self.show_train_timetable,
            Toggle::LongServiceRefs => &mut self.show_long_service_refs,
            Toggle::SignalsOnRight => &mut self.signals_on_right,
            Toggle::WarningSound => &mut self.warning_sound,
            Toggle::FlashWarnings => &mut self.flash_warnings,
            Toggle::Grid => &mut self.show_grid,
            Toggle::Directions => &mut self.show_directions,
            Toggle::HeatmapRedHigh => &mut self.heatmap_red_high,
        };
        *value = !*value;
    }

    /// The stored settings, or the defaults if there is no file or it cannot be read.
    pub fn load(path: &Path) -> Self {
        let small = fs::metadata(path).is_ok_and(|at| at.is_file() && at.len() <= MAX_BYTES);
        small
            .then(|| fs::read(path).ok())
            .flatten()
            .and_then(|bytes| serde_json::from_slice::<Map<String, Value>>(&bytes).ok())
            .map(|stored| Self::from_object(&stored))
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut stored = Map::new();
        stored.insert("theme".to_owned(), self.theme.key().into());
        stored.insert("saveFormat".to_owned(), format_key(self.save_format).into());
        for toggle in Toggle::ALL {
            stored.insert(toggle.key().to_owned(), self.is_on(toggle).into());
        }
        write_atomic(path, Value::Object(stored).to_string().as_bytes())
    }
}

/// Writes a file so that it holds either what it did or all of `bytes`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "It is not a file name."))?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // why: beside the file, as a rename cannot cross from one disk to another.
    let mut part = name.to_os_string();
    part.push(format!(".{}.part", std::process::id()));
    let part = path.with_file_name(part);
    let written = fs::File::create(&part)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&part, path));
    if written.is_err() {
        // why: the failure to write is what there is to report, not this.
        let _ = fs::remove_file(&part);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("rail-settings-{}-{name}", std::process::id()))
    }

    #[test]
    fn what_is_saved_comes_back() {
        let path = temp("round").join("settings.json");
        let mut settings = Settings {
            theme: ThemeChoice::Dark,
            save_format: DocumentFileFormat::Json,
            ..Settings::default()
        };
        for toggle in Toggle::ALL {
            settings.flip(toggle);
        }
        settings.save(&path).unwrap();
        let raw: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(raw.get("saveFormat").and_then(Value::as_str), Some("json"));
        assert_eq!(Settings::load(&path), settings);
        let folder = path.parent().unwrap();
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_from_before_the_editor_still_loads() {
        let path = temp("older.json");
        fs::write(&path, r#"{"theme":"dark","showTrackInfo":true}"#).unwrap();
        let settings = Settings::load(&path);
        assert_eq!(settings.theme, ThemeChoice::Dark);
        assert_eq!(settings.save_format, DocumentFileFormat::Yaml);
        assert!(settings.show_track_info && settings.show_grid);
        assert!(!settings.show_directions && !settings.heatmap_red_high);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_damaged_value_costs_only_itself() {
        let path = temp("damaged.json");
        fs::write(
            &path,
            r#"{"flashWarnings":"no","warningSound":false,"theme":7,"saveFormat":"toml"}"#,
        )
        .unwrap();
        let settings = Settings::load(&path);
        assert!(settings.flash_warnings && !settings.warning_sound);
        assert_eq!(settings.theme, ThemeChoice::System);
        assert_eq!(settings.save_format, DocumentFileFormat::Yaml);
        for bad in ["[1]", "not json", ""] {
            fs::write(&path, bad).unwrap();
            assert_eq!(Settings::load(&path), Settings::default(), "{bad}");
        }
        fs::remove_file(&path).unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }
}
