//! New timetables, and timetables as files.

use super::time::SimTime;
use super::timetable_schema::{InvalidTimetableError, one_line, parse_timetable};
use super::types::{Timetable, TrainSpec};
use crate::yaml::{self, YamlError};

/// why: bump when the on-disk shape changes in a backwards-incompatible way.
pub const SERIALIZED_TIMETABLE_VERSION: u32 = 1;

pub fn create_empty_timetable(start_time: SimTime) -> Timetable {
    Timetable {
        version: SERIALIZED_TIMETABLE_VERSION,
        title: None,
        start_time,
        services: Vec::new(),
        comments: Vec::new(),
    }
}

/// why: the editor must not open a new service on blank train fields.
pub fn create_default_train_spec() -> TrainSpec {
    TrainSpec {
        start_speed_kmh: 0.0,
        max_speed_kmh: 120.0,
        mass_tonnes: 200.0,
        brake_force_tonnes: 100.0,
        power_kw: 2000.0,
        signaller_speed_kmh: None,
    }
}

impl Timetable {
    /// Reads the text of a timetable file.
    pub fn from_yaml(text: &str) -> Result<Self, InvalidTimetableError> {
        let value = yaml::from_str(text)
            .map_err(|error| InvalidTimetableError(one_line(&error.to_string())))?;
        parse_timetable(value)
    }

    /// The timetable as the text of a file.
    pub fn to_yaml(&self) -> Result<String, YamlError> {
        yaml::to_string(self)
    }
}
