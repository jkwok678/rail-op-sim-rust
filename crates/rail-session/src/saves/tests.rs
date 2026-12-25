use std::thread::sleep;
use std::time::Duration;

use rail_sim::engine::{Engine, EngineOptions};
use rail_sim::types::SimCommand;

use super::*;
use crate::documents::{TUTORIAL, load_scenario};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("rail-saves-{}", new_save_id())))
    }

    fn store(&self) -> SaveStore {
        SaveStore::new(&self.0)
    }

    fn file(&self, id: &str, name: &str) -> PathBuf {
        self.0.join(id).join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn documents() -> SavedDocuments {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).unwrap();
    SavedDocuments {
        name: railway.name,
        railway: railway.map,
        timetable: timetable.timetable,
        save_format: DocumentFileFormat::Json,
    }
}

fn snapshot() -> Arc<EngineSnapshot> {
    let (railway, timetable) = load_scenario(&TUTORIAL, TUTORIAL.default_timetable).unwrap();
    let mut engine = Engine::new(EngineOptions::new(
        &railway.map,
        timetable.timetable.as_ref().clone(),
    ))
    .unwrap();
    engine.handle(SimCommand::Run);
    engine.advance(120.0);
    Arc::new(engine.snapshot())
}

fn contents(mode: AppMode, operate: Option<Arc<EngineSnapshot>>) -> SaveContents {
    SaveContents {
        mode,
        operate,
        documents: Some(documents()),
    }
}

fn write(store: &SaveStore, id: &str) -> u64 {
    store
        .write(id, id, |_| contents(AppMode::Operate, Some(snapshot())))
        .unwrap()
}

fn session_only(store: &SaveStore, id: &str, operate: Option<Arc<EngineSnapshot>>) -> u64 {
    store
        .write(id, id, |_| SaveContents {
            mode: AppMode::Operate,
            operate,
            documents: None,
        })
        .unwrap()
}

fn names(store: &SaveStore) -> Vec<String> {
    store.list().unwrap().into_iter().map(|s| s.id).collect()
}

#[test]
fn round_trips_the_documents_the_mode_and_the_session() {
    let folder = Folder::new();
    let store = folder.store();
    let session = snapshot();
    let stamp = store
        .write("a", "Monday", |_| {
            contents(AppMode::Operate, Some(session.clone()))
        })
        .unwrap();
    let opened = store.read("a").unwrap();
    assert_eq!(opened.record.name, "Monday");
    assert_eq!(opened.record.mode, AppMode::Operate);
    assert_eq!(opened.record.documents_at, stamp);
    assert_eq!(
        opened.documents.railway.to_serialized(),
        documents().railway.to_serialized()
    );
    assert_eq!(opened.documents.timetable, documents().timetable);
    assert_eq!(opened.documents.save_format, DocumentFileFormat::Json);
    assert_eq!(opened.operate, Some(session));
    assert!(opened.stored_session && !opened.session_lost());
}

#[test]
fn says_when_a_save_is_not_there() {
    let folder = Folder::new();
    let store = folder.store();
    assert_eq!(store.list(), Ok(Vec::new()));
    for id in ["nope", "../a", "", ".lock"] {
        assert_eq!(store.read(id).unwrap_err(), SaveError::NoLongerThere);
    }
    assert_eq!(store.rename("nope", "Mine"), Err(SaveError::NoLongerThere));
    assert_eq!(store.delete("nope"), Ok(()));
    assert!(matches!(
        store.write("../a", "a", |_| contents(AppMode::Railway, None)),
        Err(SaveError::NothingSaved(_))
    ));
}

#[test]
fn lists_the_newest_first_and_passes_over_a_damaged_one() {
    let folder = Folder::new();
    let store = folder.store();
    for id in ["old", "middle", "new"] {
        write(&store, id);
        sleep(Duration::from_millis(5));
    }
    fs::remove_file(folder.file("old", "details.json")).unwrap();
    fs::write(folder.file("old", "details.json"), "{ half").unwrap();
    fs::create_dir_all(folder.0.join("empty")).unwrap();
    fs::write(folder.0.join("stray"), "x").unwrap();
    // why: the list must not open the documents.
    fs::write(folder.0.join("new").join("extra"), "kept").unwrap();
    assert_eq!(names(&store), ["new", "middle"]);
    assert_eq!(
        store.read("old").unwrap_err().to_string(),
        "This save cannot be opened. Part of it is missing or damaged."
    );
    write(&store, "new");
    assert!(folder.file("new", "extra").is_file());
}

#[test]
fn refuses_a_save_from_a_newer_version_and_one_too_large() {
    let folder = Folder::new();
    let store = folder.store();
    write(&store, "a");
    let details = folder.file("a", "details.json");
    let text = fs::read_to_string(&details).unwrap();
    fs::write(
        &details,
        text.replace("\"formatVersion\": 1", "\"formatVersion\": 2"),
    )
    .unwrap();
    assert_eq!(
        store.read("a").unwrap_err().to_string(),
        "This save cannot be opened. It was saved by a newer version of the app."
    );
    fs::write(&details, format!("{text}{}", " ".repeat(70_000))).unwrap();
    assert!(store.read("a").is_err());
    assert_eq!(names(&store), [""; 0]);
}

#[test]
fn deletes_every_part_of_a_save_and_leaves_the_others() {
    let folder = Folder::new();
    let store = folder.store();
    write(&store, "a");
    write(&store, "b");
    fs::create_dir_all(folder.0.join(".deleted-earlier")).unwrap();
    store.delete("a").unwrap();
    assert_eq!(names(&store), ["b"]);
    let left: Vec<_> = fs::read_dir(&folder.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name != ".lock")
        .collect();
    assert_eq!(left, ["b"]);
}

#[test]
fn renames_a_save_and_nothing_else() {
    let folder = Folder::new();
    let store = folder.store();
    write(&store, "a");
    write(&store, "b");
    let before = store.read("a").unwrap().record;
    store.rename("a", "  CON / “night” ").unwrap();
    let after = store.read("a").unwrap().record;
    assert_eq!(after.name, "CON / “night”");
    assert_eq!(
        SaveRecord {
            name: before.name.clone(),
            ..after
        },
        before
    );
    assert_eq!(store.rename("a", "   "), Err(SaveError::NoName));
    assert_eq!(
        store.rename("a", "B"),
        Err(SaveError::NameTaken("b".to_owned()))
    );
    assert_eq!(store.rename("b", "B"), Ok(()));
    assert_eq!(store.named("con / “NIGHT”").unwrap().unwrap().id, "a");
}

#[test]
fn the_autosave_has_no_name_of_the_players() {
    let folder = Folder::new();
    let store = folder.store();
    write(&store, store.autosave_id());
    assert_eq!(store.named(AUTOSAVE_ID), Ok(None));
    assert_eq!(names(&store), [AUTOSAVE_ID]);
}

#[test]
fn keeps_the_date_it_was_made_when_overwritten() {
    let folder = Folder::new();
    let store = folder.store();
    write(&store, "a");
    let first = store.read("a").unwrap().record;
    sleep(Duration::from_millis(5));
    write(&store, "a");
    let second = store.read("a").unwrap().record;
    assert_eq!(second.created_at, first.created_at);
    assert!(second.updated_at > first.updated_at);
}

#[test]
fn leaves_the_documents_and_their_stamp_alone_when_given_none() {
    let folder = Folder::new();
    let store = folder.store();
    let mut seen = Vec::new();
    let mut capture = |documents: Option<SavedDocuments>| {
        store.write("a", "a", |stored| {
            seen.push(stored);
            SaveContents {
                mode: AppMode::Operate,
                operate: None,
                documents,
            }
        })
    };
    let stamp = capture(Some(documents())).unwrap();
    let railway = folder.file("a", &format!("railway.{stamp}.yaml"));
    let written = fs::metadata(&railway).unwrap().modified().unwrap();
    assert_eq!(capture(None), Ok(stamp));
    assert_eq!(seen, [None, Some(stamp)]);
    assert_eq!(fs::metadata(&railway).unwrap().modified().unwrap(), written);
}

#[test]
fn stores_nothing_when_there_are_no_documents_to_go_with() {
    let folder = Folder::new();
    let store = folder.store();
    let refused = store.write("a", "a", |_| SaveContents {
        mode: AppMode::Operate,
        operate: None,
        documents: None,
    });
    assert!(matches!(refused, Err(SaveError::NothingSaved(_))));
    assert_eq!(names(&store), [""; 0]);
}

#[test]
fn drops_the_stored_session_when_there_is_none_any_more() {
    let folder = Folder::new();
    let store = folder.store();
    let stamp = write(&store, "a");
    session_only(&store, "a", None);
    let opened = store.read("a").unwrap();
    assert_eq!(opened.operate, None);
    assert!(!opened.stored_session);
    assert!(!folder.file("a", &format!("operate.{stamp}.json")).exists());
}

#[test]
fn gives_documents_replaced_within_a_millisecond_a_different_stamp() {
    let folder = Folder::new();
    let store = folder.store();
    assert!(write(&store, "a") < write(&store, "a"));
}

#[test]
fn a_session_that_cannot_be_read_costs_only_the_session() {
    let folder = Folder::new();
    let store = folder.store();
    let stamp = write(&store, "a");
    let path = folder.file("a", &format!("operate.{stamp}.json"));
    let good = fs::read_to_string(&path).unwrap();
    let other_documents = good.replace(&format!("\"documentsAt\":{stamp}"), "\"documentsAt\":1");
    let another_railway = good.replace("\"lies\":[", "\"lies\":[0,");
    let damaged = good.replace("\"run\":\"", "\"run\":\"not");
    for text in [
        "",
        "garbage",
        &good[..good.len() / 2],
        &other_documents,
        &another_railway,
        &damaged,
    ] {
        assert_ne!(text, good);
        fs::write(&path, text).unwrap();
        let opened = store.read("a").unwrap();
        assert!(opened.session_lost(), "{text:.40}");
        assert_eq!(
            opened.documents.railway.to_serialized(),
            documents().railway.to_serialized()
        );
    }
    fs::remove_file(&path).unwrap();
    assert!(store.read("a").unwrap().session_lost());
    assert!(session_lost_message("a").starts_with("The session in “a” cannot be resumed"));
}

#[test]
fn a_missing_or_damaged_document_is_said() {
    let folder = Folder::new();
    let store = folder.store();
    let stamp = write(&store, "a");
    let timetable = folder.file("a", &format!("timetable.{stamp}.yaml"));
    fs::write(&timetable, "services: [").unwrap();
    assert_eq!(
        store.read("a").unwrap_err().to_string(),
        "This save cannot be opened. File is not valid YAML."
    );
    fs::remove_file(&timetable).unwrap();
    assert!(store.read("a").is_err());
    // why: with a document gone, the next write is told there are none, and puts them back.
    let mut told = Some(0);
    store
        .write("a", "a", |stored| {
            told = stored;
            contents(AppMode::Railway, None)
        })
        .unwrap();
    assert_eq!(told, None);
    assert!(store.read("a").is_ok());
}

#[test]
fn a_crash_before_the_details_are_written_leaves_the_old_save() {
    let folder = Folder::new();
    let store = folder.store();
    let stamp = write(&store, "a");
    let old = store.read("a").unwrap();
    let next = stamp + 1;
    for name in [
        format!("railway.{next}.yaml"),
        format!("timetable.{next}.yaml"),
        format!("operate.{next}.json"),
        format!(".details.json.{next}.tmp"),
    ] {
        fs::write(folder.file("a", &name), "half").unwrap();
    }
    let opened = store.read("a").unwrap();
    assert_eq!(opened.record, old.record);
    assert_eq!(opened.operate, old.operate);
    write(&store, "a");
    let left = fs::read_dir(folder.0.join("a")).unwrap().count();
    assert_eq!(left, 4);
}

#[test]
fn captures_no_session_outside_operate_mode_or_after_it_failed() {
    let kept = |mode, failed| {
        SaveContents::new(mode, failed, Some(snapshot()), None)
            .operate
            .is_some()
    };
    assert!(kept(AppMode::Operate, false));
    assert!(!kept(AppMode::Operate, true));
    assert!(!kept(AppMode::Railway, false));
    assert!(!kept(AppMode::Timetable, false));
}

#[test]
fn a_save_keeps_what_its_railway_was_called() {
    let folder = Folder::new();
    let store = folder.store();
    write(&store, "a");
    let name = documents().name;
    assert_eq!(store.read("a").unwrap().documents.name, name);
    session_only(&store, "a", None);
    assert_eq!(store.read("a").unwrap().documents.name, name);
}

#[test]
fn damaged_saves_are_listed_apart() {
    let folder = Folder::new();
    let store = folder.store();
    assert!(store.damaged().unwrap().is_empty());
    write(&store, "a");
    write(&store, "b");
    fs::write(folder.file("b", DETAILS), "{").unwrap();
    assert_eq!(names(&store), ["a"]);
    let damaged = store.damaged().unwrap();
    assert_eq!(damaged.len(), 1);
    assert_eq!(damaged[0].id, "b");
    store.delete("b").unwrap();
    assert!(store.damaged().unwrap().is_empty());
}

#[test]
fn a_save_that_cannot_be_read_is_set_aside_and_kept() {
    let folder = Folder::new();
    let store = folder.store();
    assert!(store.read_or_set_aside(AUTOSAVE_ID).unwrap().is_none());
    write(&store, AUTOSAVE_ID);
    assert!(store.read_or_set_aside(AUTOSAVE_ID).unwrap().is_some());
    fs::write(folder.file(AUTOSAVE_ID, DETAILS), "not json").unwrap();
    let aside = store.read_or_set_aside(AUTOSAVE_ID).unwrap_err();
    assert!(aside.kept_at.join(DETAILS).is_file());
    assert!(!folder.0.join(AUTOSAVE_ID).exists());
    assert!(store.damaged().unwrap().is_empty());
    write(&store, AUTOSAVE_ID);
    store.delete(AUTOSAVE_ID).unwrap();
    assert!(aside.kept_at.join(DETAILS).is_file());
}
