//! Opening railway and timetable files, the bundled scenarios, and whether they can be operated.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use indexmap::IndexSet;
use rail_core::map::connectivity::{ConnectivityReport, connectivity_report};
use rail_core::map::{NamedRef, RailMap, SerializedMap};
use rail_core::timetable::{
    Cell, Timetable, has_errors, is_timetable_document, parse_timetable, validate_timetable,
};
use rail_core::yaml;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::saves::AppMode;

mod piece_clipboard;
mod scenarios;

pub use piece_clipboard::{piece_from_text, piece_to_text};
pub use scenarios::{
    PASSING_LOOP, SCENARIOS, Scenario, ScenarioTimetable, TUTORIAL, load_scenario,
};

/// why: far past the largest railway with its pictures, so only a file that is not one is refused.
pub(crate) const MAX_DOCUMENT_BYTES: u64 = 100 * 1024 * 1024;

/// why: each run is held in the session and saved with it, so an absurd repeat count would freeze it.
pub const MAX_RUNS: u64 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DocumentFileFormat {
    Json,
    Yaml,
}

/// why: with no extension, JSON objects and arrays start with `{` or `[`; anything else is YAML.
pub fn infer_document_format(filename: Option<&str>, text: Option<&str>) -> DocumentFileFormat {
    let lower = filename.unwrap_or_default().to_lowercase();
    if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        return DocumentFileFormat::Yaml;
    }
    if lower.ends_with(".json") {
        return DocumentFileFormat::Json;
    }
    let trimmed = text.unwrap_or_default().trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        DocumentFileFormat::Json
    } else {
        DocumentFileFormat::Yaml
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DocumentError {
    /// `name` is the file's, so a player who picked two knows which one is wrong.
    #[error("{name}: {reason}")]
    File { name: String, reason: String },
    #[error("{scenario} has no timetable \"{id}\".")]
    NoSuchTimetable { scenario: String, id: String },
}

#[derive(Debug, Clone)]
pub struct RailwayFile {
    pub name: String,
    /// What is kept in a save, pictures and all.
    pub data: Arc<SerializedMap>,
    pub map: Arc<RailMap>,
    pub format: DocumentFileFormat,
}

#[derive(Debug, Clone)]
pub struct TimetableFile {
    pub name: String,
    pub timetable: Arc<Timetable>,
    pub format: DocumentFileFormat,
}

#[derive(Debug, Clone)]
pub enum Document {
    Railway(RailwayFile),
    Timetable(TimetableFile),
}

/// why: the message of a YAML or a timetable reader can run over several lines.
fn one_line(message: &str) -> String {
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn syntax_message(format: DocumentFileFormat) -> String {
    match format {
        DocumentFileFormat::Json => "File is not valid JSON.".to_owned(),
        DocumentFileFormat::Yaml => "File is not valid YAML.".to_owned(),
    }
}

fn decode(text: &str, format: DocumentFileFormat) -> Result<serde_json::Value, String> {
    match format {
        DocumentFileFormat::Json => serde_json::from_str(text).map_err(|_| syntax_message(format)),
        DocumentFileFormat::Yaml => yaml::from_str(text).map_err(|_| syntax_message(format)),
    }
}

/// why: a `services` list is what tells a timetable from a map when both can be picked together.
pub fn is_timetable_text(text: &str, format: DocumentFileFormat) -> bool {
    decode(text, format).is_ok_and(|value| is_timetable_document(&value))
}

pub(crate) fn parse_map_text(
    text: &str,
    format: DocumentFileFormat,
) -> Result<(SerializedMap, RailMap), String> {
    if format == DocumentFileFormat::Json && serde_json::from_str::<IgnoredAny>(text).is_err() {
        return Err(syntax_message(format));
    }
    // why: JSON is read as the YAML it also is, by the one reader that checks a railway.
    let data = SerializedMap::parse(text).map_err(|error| {
        if yaml::from_str::<IgnoredAny>(text).is_err() {
            syntax_message(format)
        } else {
            error.to_string()
        }
    })?;
    let map = RailMap::from_serialized(&data).map_err(|error| one_line(&error.to_string()))?;
    Ok((data, map))
}

pub(crate) fn parse_timetable_text(
    text: &str,
    format: DocumentFileFormat,
) -> Result<Timetable, String> {
    parse_timetable(decode(text, format)?).map_err(|error| one_line(&error.to_string()))
}

fn railway_from_text(
    name: &str,
    text: &str,
    format: DocumentFileFormat,
) -> Result<RailwayFile, DocumentError> {
    let (data, map) = parse_map_text(text, format).map_err(|reason| file_error(name, reason))?;
    Ok(RailwayFile {
        name: name.to_owned(),
        data: Arc::new(data),
        map: Arc::new(map),
        format,
    })
}

fn timetable_from_text(
    name: &str,
    text: &str,
    format: DocumentFileFormat,
) -> Result<TimetableFile, DocumentError> {
    let timetable =
        parse_timetable_text(text, format).map_err(|reason| file_error(name, reason))?;
    Ok(TimetableFile {
        name: name.to_owned(),
        timetable: Arc::new(timetable),
        format,
    })
}

fn file_error(name: &str, reason: impl Into<String>) -> DocumentError {
    DocumentError::File {
        name: name.to_owned(),
        reason: reason.into(),
    }
}

/// why: the length is what is read and not what the file system says, and only a
/// plain file is opened, as a pipe would never end.
pub(crate) fn read_text(path: &Path, limit: u64) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind};
    if !std::fs::metadata(path)?.is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "It is not a file."));
    }
    let mut text = String::new();
    File::open(path)?
        .take(limit.saturating_add(1))
        .read_to_string(&mut text)?;
    if u64::try_from(text.len()).map_or(true, |length| length > limit) {
        return Err(Error::new(ErrorKind::InvalidData, "It is too large."));
    }
    Ok(text)
}

fn read_file(path: &Path) -> Result<(String, String, DocumentFileFormat), DocumentError> {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    let text = read_text(path, MAX_DOCUMENT_BYTES)
        .map_err(|error| file_error(&name, format!("The file could not be read. {error}")))?;
    let format = infer_document_format(Some(&name), Some(&text));
    Ok((name, text, format))
}

/// The text of a railway file.
pub fn encode_railway(map: &RailMap, format: DocumentFileFormat) -> Result<String, String> {
    let data = map.to_serialized();
    match format {
        DocumentFileFormat::Json => {
            serde_json::to_string_pretty(&data).map_err(|error| error.to_string())
        }
        DocumentFileFormat::Yaml => yaml::to_string(&data).map_err(|error| error.to_string()),
    }
}

/// The text of a timetable file.
pub fn encode_timetable(
    timetable: &Timetable,
    format: DocumentFileFormat,
) -> Result<String, String> {
    match format {
        DocumentFileFormat::Json => {
            serde_json::to_string_pretty(timetable).map_err(|error| error.to_string())
        }
        DocumentFileFormat::Yaml => timetable.to_yaml().map_err(|error| error.to_string()),
    }
}

/// Reads the text of a file that may be either document.
pub fn parse_document(name: &str, text: &str) -> Result<Document, DocumentError> {
    let format = infer_document_format(Some(name), Some(text));
    if is_timetable_text(text, format) {
        timetable_from_text(name, text, format).map(Document::Timetable)
    } else {
        railway_from_text(name, text, format).map(Document::Railway)
    }
}

/// Opens a file that may be either document.
pub fn read_document(path: &Path) -> Result<Document, DocumentError> {
    let (name, text, _) = read_file(path)?;
    parse_document(&name, &text)
}

pub fn open_railway(path: &Path) -> Result<RailwayFile, DocumentError> {
    let (name, text, format) = read_file(path)?;
    railway_from_text(&name, &text, format)
}

pub fn open_timetable(path: &Path) -> Result<TimetableFile, DocumentError> {
    let (name, text, format) = read_file(path)?;
    timetable_from_text(&name, &text, format)
}

/// why: counted, not listed, as the list is what a huge repeat count would make too long.
pub fn run_total(timetable: &Timetable) -> u64 {
    timetable.services.iter().fold(0_u64, |total, service| {
        let repeats = service.repeat.map_or(0, |repeat| repeat.count);
        total.saturating_add(u64::try_from(repeats).unwrap_or(0).saturating_add(1))
    })
}

/// Why a railway and timetable cannot be operated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OperateBlocked {
    #[error("Build a railway first")]
    NoRailway,
    #[error("Finish the railway first — every element named and directed")]
    Unfinished,
    #[error("Write a timetable first")]
    NoTimetable,
    #[error("The timetable has {0} runs in all, and at most 20,000 can be operated")]
    TooManyRuns(u64),
    #[error("Fix the timetable's errors first")]
    TimetableErrors,
}

impl OperateBlocked {
    /// What the player is told of a locked mode: `Operate is locked — Write a timetable first`.
    pub fn notice(self, mode: AppMode) -> String {
        format!("{} is locked — {self}", mode.label())
    }
}

/// Why no timetable can be written for a railway, from its report.
///
/// why: services book named platforms and run along preferred directions, so joined is not enough.
pub fn railway_blocked(report: &ConnectivityReport) -> Option<OperateBlocked> {
    if report.complete {
        None
    } else if report.total == 0 {
        Some(OperateBlocked::NoRailway)
    } else {
        Some(OperateBlocked::Unfinished)
    }
}

/// why: operate needs a complete railway plus a timetable that has services and no errors.
pub fn check_operate(map: &RailMap, timetable: &Timetable) -> Result<(), OperateBlocked> {
    if let Some(blocked) = railway_blocked(&connectivity_report(map)) {
        return Err(blocked);
    }
    if timetable.services.is_empty() {
        return Err(OperateBlocked::NoTimetable);
    }
    // why: asked before the rules are run, which have no need to see a timetable that size.
    let runs = run_total(timetable);
    if runs > MAX_RUNS {
        return Err(OperateBlocked::TooManyRuns(runs));
    }
    if has_errors(&validate_timetable(timetable, Some(map))) {
        return Err(OperateBlocked::TimetableErrors);
    }
    Ok(())
}

/// Where the faults are, each cell once.
pub fn problem_cells(map: &RailMap, report: &ConnectivityReport) -> Vec<Cell> {
    let of_track = |id| map.track(id).map(|track| (track.x, track.y));
    let of_element = |element| match element {
        NamedRef::Track(id) => of_track(id),
        NamedRef::NamedLocation(wanted) => map
            .named_locations()
            .find(|&(id, _)| id == wanted)
            .map(|(_, location)| (location.x, location.y)),
        NamedRef::Concourse(wanted) => map
            .concourses()
            .find(|&(id, _)| id == wanted)
            .map(|(_, concourse)| (concourse.x, concourse.y)),
    };
    let dangling = report.dangling.iter().map(|fault| of_track(fault.track));
    let unpaired = report.unpaired_linked.iter().map(|&id| of_track(id));
    let unnamed = report.unnamed.iter().map(|&element| of_element(element));
    let undirected = report.undirected.iter().map(|&id| of_track(id));
    let broken = report
        .broken_routes
        .iter()
        .map(|fault| of_track(fault.track));
    let cells: IndexSet<Cell> = dangling
        .chain(unpaired)
        .chain(unnamed)
        .chain(undirected)
        .chain(broken)
        .flatten()
        .map(|(gx, gy)| Cell { gx, gy })
        .collect();
    cells.into_iter().collect()
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {}", noun(n, one))
}

fn noun(n: usize, one: &str) -> String {
    if n == 1 {
        one.to_owned()
    } else {
        format!("{one}s")
    }
}

/// why: directions need joined track, so whatever sets them names the fault in the way. `None` when there is none.
pub fn connection_problem(map: &RailMap, report: &ConnectivityReport) -> Option<String> {
    if report.total == 0 {
        return Some("place some track first".to_owned());
    }
    if report.connected {
        return None;
    }
    let at = problem_cells(map, report)
        .first()
        .map_or_else(String::new, |cell| {
            format!(" (first at {}, {})", cell.gx, cell.gy)
        });
    let dangling = report.dangling.len();
    let unpaired = report.unpaired_linked.len();
    Some(if dangling > 0 {
        let have = if dangling == 1 {
            "track has"
        } else {
            "tracks have"
        };
        format!("{dangling} {have} an open end{at}")
    } else if unpaired > 0 {
        format!("{}{at}", plural(unpaired, "unpaired portal"))
    } else {
        "join the tracks first".to_owned()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectivityTone {
    Muted,
    /// why: physical joining unlocks the direction tool, and this is kept for a complete railway.
    Complete,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityPill {
    pub label: String,
    pub tone: ConnectivityTone,
}

/// why: found by cell and not by place in the list, which moves as problems are fixed.
fn where_label(issues: &[Cell], shown: Option<Cell>) -> String {
    let at = shown.and_then(|shown| issues.iter().position(|&cell| cell == shown));
    let Some(cell) = issues.get(at.unwrap_or(0)) else {
        return String::new();
    };
    let place = format!("({}, {})", cell.gx, cell.gy);
    match at {
        None => format!(" · first at {place}"),
        Some(at) => format!(" · place {} of {} at {place}", at + 1, issues.len()),
    }
}

pub fn describe_connectivity(
    map: &RailMap,
    report: &ConnectivityReport,
    shown: Option<Cell>,
) -> ConnectivityPill {
    let pill = |label, tone| ConnectivityPill { label, tone };
    if report.total == 0 {
        return pill("No tracks".to_owned(), ConnectivityTone::Muted);
    }
    let tracks = plural(report.total, "track");
    if report.complete {
        return pill(format!("{tracks} · complete"), ConnectivityTone::Complete);
    }
    // why: listed in the order the pill names them.
    let [dangling, unpaired, unnamed, undirected, broken] = [
        report.dangling.len(),
        report.unpaired_linked.len(),
        report.unnamed.len(),
        report.undirected.len(),
        report.broken_routes.len(),
    ];
    let faults: Vec<String> = [
        (dangling, format!("{dangling} with open ends")),
        (
            unpaired,
            format!("{unpaired} unpaired {}", noun(unpaired, "portal")),
        ),
        (unnamed, format!("{unnamed} unnamed")),
        (
            undirected,
            format!("{undirected} without {}", noun(undirected, "direction")),
        ),
        (broken, format!("{broken} broken {}", noun(broken, "route"))),
    ]
    .into_iter()
    .filter(|&(count, _)| count > 0)
    .map(|(_, phrase)| phrase)
    .collect();
    let faults = if faults.is_empty() {
        "incomplete".to_owned()
    } else {
        faults.join(", ")
    };
    let at = where_label(&problem_cells(map, report), shown);
    pill(
        format!("{tracks} · {faults}{at}"),
        ConnectivityTone::Warning,
    )
}

#[cfg(test)]
mod tests;
