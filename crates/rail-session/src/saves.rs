//! Saved railways, timetables and sessions, a folder for each.
//!
//! why: the files of one save are named with the stamp of its documents, and
//! `details.json`, written last, says which stamp counts. So a crash at any
//! moment leaves the old save or the new one, never a mixture.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rail_core::map::RailMap;
use rail_core::timetable::Timetable;
use rail_sim::graph::build_graph;
use rail_sim::snapshot::{EngineSnapshot, check_snapshot_fits, parse_engine_snapshot};
use serde::{Deserialize, Serialize};

use crate::documents::{
    DocumentFileFormat, MAX_DOCUMENT_BYTES, encode_railway, parse_map_text, parse_timetable_text,
    read_text,
};

/// why: the one save the app writes itself, distinct from a named one.
pub const AUTOSAVE_ID: &str = "autosave";
pub const AUTOSAVE_NAME: &str = "Autosave";

const FORMAT_VERSION: u32 = 1;
const DETAILS: &str = "details.json";
const LOCK: &str = ".lock";
const DELETED: &str = ".deleted-";
const MAX_DETAILS_BYTES: u64 = 64 * 1024;
const DAMAGED: &str = "Part of it is missing or damaged.";

/// Where saves are kept on this system, or `None` when it has no such place.
pub fn default_folder() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("rail-op-sim").join("saves"))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppMode {
    #[default]
    Railway,
    Timetable,
    Operate,
}

impl AppMode {
    /// What a list of saves calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Railway => "Railway",
            Self::Timetable => "Timetable",
            Self::Operate => "Operate",
        }
    }

    /// What the player was doing, for the offer to resume it.
    pub fn activity(self) -> &'static str {
        match self {
            Self::Railway => "Building a railway",
            Self::Timetable => "Writing a timetable",
            Self::Operate => "Operating",
        }
    }
}

/// When a save was written, on the player's clock: `5 Mar 2026, 14:07`.
pub fn saved_at(ms: u64) -> String {
    i64::try_from(ms)
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .map_or_else(String::new, |at| {
            at.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%-d %b %Y, %H:%M")
                .to_string()
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRecord {
    pub id: String,
    pub name: String,
    /// Milliseconds since 1970, as `updated_at`.
    pub created_at: u64,
    pub updated_at: u64,
    pub mode: AppMode,
    /// why: stamps the documents this save goes with, so a session is only ever read with those.
    pub documents_at: u64,
}

#[derive(Debug, Clone)]
pub struct SavedDocuments {
    /// What the railway was opened as.
    pub name: String,
    /// why: shared with the editor, so that it is written out off the main thread.
    pub railway: Arc<RailMap>,
    pub timetable: Arc<Timetable>,
    pub save_format: DocumentFileFormat,
}

#[derive(Debug, Clone)]
pub struct SaveContents {
    /// why: resume returns to the mode the player left.
    pub mode: AppMode,
    /// why: the operate session as it stood, or `None` when none was open.
    pub operate: Option<Arc<EngineSnapshot>>,
    /// why: `None` when the ones already stored are still right.
    pub documents: Option<SavedDocuments>,
}

impl SaveContents {
    /// why: a session that failed has nothing worth resuming, and resuming it would fail again.
    pub fn new(
        mode: AppMode,
        session_failed: bool,
        snapshot: Option<Arc<EngineSnapshot>>,
        documents: Option<SavedDocuments>,
    ) -> Self {
        let resumable = mode == AppMode::Operate && !session_failed;
        Self {
            mode,
            operate: snapshot.filter(|_| resumable),
            documents,
        }
    }
}

/// A save that has been read.
#[derive(Debug, Clone)]
pub struct OpenedSave {
    pub record: SaveRecord,
    pub documents: SavedDocuments,
    /// Checked against the railway of `documents`.
    pub operate: Option<Arc<EngineSnapshot>>,
    /// why: a session that cannot be read is dropped, so only this says there was one.
    pub stored_session: bool,
}

impl OpenedSave {
    pub fn session_lost(&self) -> bool {
        self.stored_session && self.operate.is_none()
    }
}

/// A folder that holds no save that can be listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamagedSave {
    pub id: String,
    pub problem: SaveError,
}

/// A save that could not be read, and has been moved out of the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAside {
    pub problem: SaveError,
    pub kept_at: PathBuf,
}

/// What a player is told before a save is opened without its session.
pub fn session_lost_message(name: &str) -> String {
    format!(
        "The session in “{name}” cannot be resumed, as it is damaged or from another version. Open it again to start its timetable from the beginning."
    )
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SaveError {
    #[error("That save is no longer there.")]
    NoLongerThere,
    #[error("This save cannot be opened. {0}")]
    Unusable(String),
    #[error("Nothing was saved. {0}")]
    NothingSaved(String),
    #[error("Your saves could not be read. {0}")]
    List(String),
    #[error("The save could not be changed. {0}")]
    Change(String),
    #[error("Enter a name for the save.")]
    NoName,
    #[error("There is already a save called “{0}”.")]
    NameTaken(String),
}

/// The name as typed, without the spaces around it.
pub fn checked_name(typed: &str) -> Result<&str, SaveError> {
    let name = typed.trim();
    if name.is_empty() {
        Err(SaveError::NoName)
    } else {
        Ok(name)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Details {
    format_version: u32,
    id: String,
    name: String,
    created_at: u64,
    updated_at: u64,
    mode: AppMode,
    documents_at: u64,
    save_format: DocumentFileFormat,
    session: bool,
    #[serde(default)]
    railway_name: String,
}

impl Details {
    fn record(self, id: &str) -> SaveRecord {
        SaveRecord {
            // why: the folder is what finds a save, and a copied one still says the old id.
            id: id.to_owned(),
            name: self.name,
            created_at: self.created_at,
            updated_at: self.updated_at,
            mode: self.mode,
            documents_at: self.documents_at,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OperateOut<'a> {
    documents_at: u64,
    snapshot: &'a EngineSnapshot,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OperateIn {
    documents_at: u64,
    snapshot: serde_json::Value,
}

/// The names of the files that go with one stamp.
struct Parts {
    railway: String,
    timetable: String,
    operate: String,
}

impl Parts {
    fn of(stamp: u64) -> Self {
        Self {
            railway: format!("railway.{stamp}.yaml"),
            timetable: format!("timetable.{stamp}.yaml"),
            operate: format!("operate.{stamp}.json"),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// why: letters, digits and dashes only, so an id can never name a path outside the folder.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// why: the folder of a new save, which is safe on every system whatever the save is called.
pub fn new_save_id() -> String {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let count = MADE.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:x}-{:x}-{count:x}", std::process::id())
}

fn sync_folder(folder: &Path) {
    // why: makes the rename last through a power cut. Not every system can open a folder, and the save is whole without it.
    if let Ok(folder) = File::open(folder) {
        let _ = folder.sync_all();
    }
}

fn write_file(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let temporary = folder.join(format!(".{name}.{}.tmp", new_save_id()));
    let written = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, folder.join(name)));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written?;
    sync_folder(folder);
    Ok(())
}

fn read_details(folder: &Path) -> Result<Details, SaveError> {
    let damaged = || SaveError::Unusable(DAMAGED.to_owned());
    let text = read_text(&folder.join(DETAILS), MAX_DETAILS_BYTES).map_err(|_| damaged())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| damaged())?;
    let version = value
        .get("formatVersion")
        .and_then(serde_json::Value::as_u64);
    if version.is_some_and(|version| version > u64::from(FORMAT_VERSION)) {
        return Err(SaveError::Unusable(
            "It was saved by a newer version of the app.".to_owned(),
        ));
    }
    serde_json::from_value(value).map_err(|_| damaged())
}

/// why: files of other stamps are what a change of documents or a crash leaves. Anything else is not the app's to remove.
fn remove_leftovers(folder: &Path, keep: &Parts, session: bool) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let ours = ["railway.", "timetable.", "operate."]
            .iter()
            .any(|start| name.starts_with(start))
            || (name.starts_with('.') && name.ends_with(".tmp"));
        let kept =
            name == keep.railway || name == keep.timetable || (session && name == keep.operate);
        if ours && !kept {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The saves in one folder.
#[derive(Debug, Clone)]
pub struct SaveStore {
    folder: PathBuf,
}

impl SaveStore {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// why: held until it is dropped, so that another copy of the app cannot tidy away files being written.
    fn lock(&self) -> io::Result<File> {
        fs::create_dir_all(&self.folder)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join(LOCK))?;
        file.lock()?;
        Ok(file)
    }

    fn save_folder(&self, id: &str) -> Option<PathBuf> {
        is_id(id).then(|| self.folder.join(id))
    }

    fn existing(&self, id: &str) -> Result<PathBuf, SaveError> {
        self.save_folder(id)
            .filter(|folder| folder.is_dir())
            .ok_or(SaveError::NoLongerThere)
    }

    /// Every save that can be read, the newest first, without opening any of them.
    pub fn list(&self) -> Result<Vec<SaveRecord>, SaveError> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(SaveError::List(error.to_string())),
        };
        let mut saves: Vec<SaveRecord> = entries
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().into_string().ok()?;
                let folder = self.save_folder(&id)?;
                Some(read_details(&folder).ok()?.record(&id))
            })
            .collect();
        saves.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(saves)
    }

    /// Every folder whose save cannot be listed, so it can be shown and deleted.
    pub fn damaged(&self) -> Result<Vec<DamagedSave>, SaveError> {
        let failed = |error: io::Error| SaveError::List(error.to_string());
        if !self.folder.is_dir() {
            return Ok(Vec::new());
        }
        // why: a save being written for the first time has no details yet.
        let _lock = self.lock().map_err(failed)?;
        let mut damaged: Vec<DamagedSave> = fs::read_dir(&self.folder)
            .map_err(failed)?
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().into_string().ok()?;
                let folder = self.save_folder(&id).filter(|folder| folder.is_dir())?;
                let problem = read_details(&folder).err()?;
                Some(DamagedSave { id, problem })
            })
            .collect();
        damaged.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(damaged)
    }

    /// The save the player has given this name, whatever its capitals. The autosave has none.
    pub fn named(&self, name: &str) -> Result<Option<SaveRecord>, SaveError> {
        let key = name.to_lowercase();
        Ok(self
            .list()?
            .into_iter()
            .find(|save| save.id != AUTOSAVE_ID && save.name.to_lowercase() == key))
    }

    /// The autosave's id, for `read` and `write`.
    pub fn autosave_id(&self) -> &'static str {
        AUTOSAVE_ID
    }

    pub fn read(&self, id: &str) -> Result<OpenedSave, SaveError> {
        let _lock = self.lock().map_err(|e| SaveError::List(e.to_string()))?;
        self.read_locked(id)
    }

    /// Reads a save, moving one that cannot be read out of the way of the next
    /// write. `Ok(None)` when there is none.
    pub fn read_or_set_aside(&self, id: &str) -> Result<Option<OpenedSave>, SetAside> {
        let left = |problem| SetAside {
            problem,
            kept_at: self.folder.join(id),
        };
        if !self.folder.is_dir() {
            return Ok(None);
        }
        // why: held across both, so another copy's good save is never the one moved.
        let _lock = self
            .lock()
            .map_err(|e| left(SaveError::List(e.to_string())))?;
        match self.read_locked(id) {
            Ok(save) => Ok(Some(save)),
            Err(SaveError::NoLongerThere) => Ok(None),
            Err(problem @ SaveError::Unusable(_)) => {
                // why: the dot keeps it out of the list, and no write or delete touches it.
                let kept_at = self
                    .folder
                    .join(format!("{id}.unreadable-{}", new_save_id()));
                let folder = self.folder.join(id);
                match fs::rename(&folder, &kept_at) {
                    Ok(()) => {
                        sync_folder(&self.folder);
                        Err(SetAside { problem, kept_at })
                    }
                    Err(_) => Err(left(problem)),
                }
            }
            Err(problem) => Err(left(problem)),
        }
    }

    fn read_locked(&self, id: &str) -> Result<OpenedSave, SaveError> {
        let damaged = || SaveError::Unusable(DAMAGED.to_owned());
        let folder = self.existing(id)?;
        let details = read_details(&folder)?;
        let parts = Parts::of(details.documents_at);
        let text =
            |name: &str| read_text(&folder.join(name), MAX_DOCUMENT_BYTES).map_err(|_| damaged());
        let format = DocumentFileFormat::Yaml;
        let (_, map) =
            parse_map_text(&text(&parts.railway)?, format).map_err(SaveError::Unusable)?;
        let timetable =
            parse_timetable_text(&text(&parts.timetable)?, format).map_err(SaveError::Unusable)?;
        let stored_session = details.session;
        let name = Some(details.railway_name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| details.name.clone());
        let operate = details
            .session
            .then(|| read_session(&folder.join(&parts.operate), details.documents_at, &map))
            .flatten();
        let documents = SavedDocuments {
            name,
            railway: Arc::new(map),
            timetable: Arc::new(timetable),
            save_format: details.save_format,
        };
        Ok(OpenedSave {
            record: details.record(id),
            documents,
            operate: operate.map(Arc::new),
            stored_session,
        })
    }

    /// Writes the save `id`, making it if it is not there, and gives the stamp
    /// of its documents. `capture` is given the stamp of the stored ones, or
    /// `None` when there are none, and decides whether to replace them.
    pub fn write(
        &self,
        id: &str,
        name: &str,
        capture: impl FnOnce(Option<u64>) -> SaveContents,
    ) -> Result<u64, SaveError> {
        let failed = |error: io::Error| SaveError::NothingSaved(error.to_string());
        let folder = self
            .save_folder(id)
            .ok_or_else(|| SaveError::NothingSaved("That is not a save.".to_owned()))?;
        let _lock = self.lock().map_err(failed)?;
        let existing = read_details(&folder).ok();
        let stored = existing.as_ref().map(|d| d.documents_at).filter(|&stamp| {
            let parts = Parts::of(stamp);
            folder.join(parts.railway).is_file() && folder.join(parts.timetable).is_file()
        });
        let SaveContents {
            mode,
            operate,
            documents,
        } = capture(stored);
        let now = now_ms();
        let previous = existing.as_ref().map_or(0, |d| d.documents_at);
        // why: always later than the last stamp, so two writes in one millisecond still differ.
        let documents_at = if documents.is_some() {
            now.max(previous.saturating_add(1))
        } else {
            stored.ok_or_else(|| {
                SaveError::NothingSaved(
                    "There are no stored railway and timetable to save with.".to_owned(),
                )
            })?
        };
        let save_format = documents.as_ref().map(|d| d.save_format);
        let save_format = save_format
            .or_else(|| existing.as_ref().map(|d| d.save_format))
            .unwrap_or(DocumentFileFormat::Yaml);
        let new_folder = !folder.is_dir();
        fs::create_dir_all(&folder).map_err(failed)?;
        if new_folder {
            sync_folder(&self.folder);
        }
        let railway_name = documents.as_ref().map(|d| d.name.clone());
        let railway_name = railway_name
            .or_else(|| existing.as_ref().map(|d| d.railway_name.clone()))
            .unwrap_or_default();
        let parts = Parts::of(documents_at);
        let unwritable = |error: &dyn std::fmt::Display| SaveError::NothingSaved(error.to_string());
        if let Some(documents) = documents {
            let railway = encode_railway(&documents.railway, DocumentFileFormat::Yaml)
                .map_err(|e| unwritable(&e))?;
            let timetable = documents.timetable.to_yaml().map_err(|e| unwritable(&e))?;
            write_file(&folder, &parts.railway, railway.as_bytes()).map_err(failed)?;
            write_file(&folder, &parts.timetable, timetable.as_bytes()).map_err(failed)?;
        }
        if let Some(snapshot) = &operate {
            let session = OperateOut {
                documents_at,
                snapshot,
            };
            let bytes = serde_json::to_vec(&session).map_err(|e| unwritable(&e))?;
            write_file(&folder, &parts.operate, &bytes).map_err(failed)?;
        }
        let details = Details {
            format_version: FORMAT_VERSION,
            id: id.to_owned(),
            name: name.to_owned(),
            created_at: existing.as_ref().map_or(now, |d| d.created_at),
            updated_at: now,
            mode,
            documents_at,
            save_format,
            session: operate.is_some(),
            railway_name,
        };
        let bytes = serde_json::to_vec_pretty(&details).map_err(|e| unwritable(&e))?;
        write_file(&folder, DETAILS, &bytes).map_err(failed)?;
        remove_leftovers(&folder, &parts, details.session);
        Ok(documents_at)
    }

    /// why: the dates stay, because the work saved under the name is no newer.
    pub fn rename(&self, id: &str, typed: &str) -> Result<(), SaveError> {
        let failed = |error: io::Error| SaveError::Change(error.to_string());
        let name = checked_name(typed)?;
        if let Some(other) = self.named(name)?.filter(|other| other.id != id) {
            return Err(SaveError::NameTaken(other.name));
        }
        let _lock = self.lock().map_err(failed)?;
        let folder = self.existing(id)?;
        let mut details = read_details(&folder)?;
        name.clone_into(&mut details.name);
        let bytes =
            serde_json::to_vec_pretty(&details).map_err(|e| SaveError::Change(e.to_string()))?;
        write_file(&folder, DETAILS, &bytes).map_err(failed)
    }

    /// Deleting a save that is not there is not an error.
    pub fn delete(&self, id: &str) -> Result<(), SaveError> {
        let failed = |error: io::Error| SaveError::Change(error.to_string());
        let _lock = self.lock().map_err(failed)?;
        if let Ok(folder) = self.existing(id) {
            // why: renamed first, so a crash part way leaves no half of a save in the list.
            let gone = self.folder.join(format!("{DELETED}{}", new_save_id()));
            fs::rename(&folder, gone).map_err(failed)?;
            sync_folder(&self.folder);
        }
        if let Ok(entries) = fs::read_dir(&self.folder) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().starts_with(DELETED) {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
        Ok(())
    }
}

/// why: a snapshot that no longer reads, or does not fit, costs only the session, not the railway and timetable.
fn read_session(path: &Path, documents_at: u64, map: &RailMap) -> Option<EngineSnapshot> {
    let text = read_text(path, MAX_DOCUMENT_BYTES).ok()?;
    let stored: OperateIn = serde_json::from_str(&text).ok()?;
    // why: a session is only good on the railway and timetable it was run on.
    if stored.documents_at != documents_at {
        return None;
    }
    let snapshot = parse_engine_snapshot(stored.snapshot).ok()?;
    check_snapshot_fits(&build_graph(map), &snapshot).ok()?;
    Some(snapshot)
}

#[cfg(test)]
mod tests;
