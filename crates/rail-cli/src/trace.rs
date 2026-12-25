//! Reading a recorded session. `tools/recorder/README.md` defines the file.

use std::fs::File;
use std::io::{BufReader, Read as _};

use flate2::read::GzDecoder;
use rail_core::map::RailMap;
use rail_core::timetable::Timetable;
use rail_sim::chances::Chances;
use rail_sim::snapshot::EngineSnapshot;
use rail_sim::types::{LogLine, MaxLateness, SimCommand, SimState};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const FORMAT: u32 = 1;

#[derive(Debug, Deserialize)]
pub struct Trace {
    format: u32,
    railway: Value,
    timetable: Value,
    pub options: Options,
    pub steps: Vec<Step>,
    pub checkpoints: Vec<Checkpoint>,
}

#[derive(Debug, Deserialize)]
pub struct Options {
    pub seed: u32,
    pub chances: Chances,
    pub snapshot: Option<EngineSnapshot>,
}

#[derive(Debug, Deserialize)]
#[serde(try_from = "StepFields")]
pub struct Step {
    pub input: Input,
    pub digest: String,
}

#[derive(Debug)]
pub enum Input {
    Handle { command: SimCommand, result: Value },
    Advance(f64),
}

/// why: `result` is there with `cmd` alone, which an untagged enum would not say when it is missing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepFields {
    cmd: Option<SimCommand>,
    result: Option<Value>,
    advance: Option<f64>,
    digest: String,
}

impl TryFrom<StepFields> for Step {
    type Error = &'static str;

    fn try_from(fields: StepFields) -> Result<Self, Self::Error> {
        let input = match (fields.cmd, fields.result, fields.advance) {
            (Some(command), Some(result), None) => Input::Handle { command, result },
            (None, None, Some(seconds)) => Input::Advance(seconds),
            _ => return Err("a step is a command with its result, or an advance"),
        };
        Ok(Self {
            input,
            digest: fields.digest,
        })
    }
}

/// The engine's whole state after a number of steps.
#[derive(Debug, Deserialize)]
pub struct Checkpoint {
    pub after: usize,
    pub snapshot: Value,
    pub view: Value,
    /// Every line since the checkpoint before.
    pub log: Value,
    pub timetables: Value,
}

/// What the digest of a step covers, borrowed from the engine.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Digested<'a> {
    pub log_cut: bool,
    pub max_lateness: &'a MaxLateness,
    pub new_log: &'a [LogLine],
    pub state: &'a SimState,
}

impl Trace {
    pub fn read(path: &str) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        let mut text = Vec::new();
        GzDecoder::new(BufReader::new(file))
            .read_to_end(&mut text)
            .map_err(|error| error.to_string())?;
        let trace: Self = serde_json::from_slice(&text).map_err(|error| error.to_string())?;
        if trace.format != FORMAT {
            return Err(format!("trace format {}, expected {FORMAT}", trace.format));
        }
        Ok(trace)
    }

    pub fn railway(&self) -> Result<RailMap, String> {
        // why: JSON is YAML too, so the railway is read as any railway file is.
        RailMap::from_yaml(&self.railway.to_string())
            .map_err(|error| format!("the railway: {error}"))
    }

    pub fn timetable(&self) -> Result<Timetable, String> {
        rail_core::timetable::parse_timetable(self.timetable.clone())
            .map_err(|error| format!("the timetable: {error}"))
    }
}

#[cfg(test)]
mod tests;
