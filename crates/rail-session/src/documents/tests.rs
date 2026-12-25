use rail_core::map::RailMap;
use rail_core::timetable::{Repeat, create_empty_timetable};

use super::*;

fn tutorial() -> (RailwayFile, TimetableFile) {
    load_scenario(&TUTORIAL, TUTORIAL.default_timetable).unwrap()
}

fn all() -> impl Iterator<Item = &'static Scenario> {
    SCENARIOS.iter().chain([&TUTORIAL, &PASSING_LOOP])
}

#[test]
fn every_scenario_names_a_default_timetable_it_has() {
    for scenario in all() {
        let ids: Vec<_> = scenario.timetables.iter().map(|t| t.id).collect();
        assert!(
            ids.contains(&scenario.default_timetable),
            "{}",
            scenario.name
        );
    }
}

#[test]
fn every_bundled_timetable_can_be_operated() {
    for scenario in all() {
        for entry in scenario.timetables {
            let (railway, timetable) = load_scenario(scenario, entry.id).unwrap();
            assert!(connectivity_report(&railway.map).complete);
            assert_eq!(timetable.timetable.services.len(), entry.services);
            assert_eq!(check_operate(&railway.map, &timetable.timetable), Ok(()));
        }
    }
}

#[test]
fn refuses_a_timetable_a_scenario_does_not_have() {
    let refused = load_scenario(&TUTORIAL, "nope").unwrap_err();
    assert_eq!(
        refused.to_string(),
        "the tutorial has no timetable \"nope\"."
    );
}

#[test]
fn takes_the_format_from_the_name_and_then_from_the_text() {
    use DocumentFileFormat::{Json, Yaml};
    assert_eq!(infer_document_format(Some("a.YML"), Some("{}")), Yaml);
    assert_eq!(infer_document_format(Some("a.json"), None), Json);
    assert_eq!(infer_document_format(Some("a"), Some("  [1]")), Json);
    assert_eq!(infer_document_format(None, Some("version: 1")), Yaml);
}

#[test]
fn saved_documents_load_unchanged_in_both_formats() {
    let (railway, timetable) = tutorial();
    let json = serde_json::to_string_pretty(railway.data.as_ref()).unwrap();
    let yaml = yaml::to_string(railway.data.as_ref()).unwrap();
    for (name, text) in [("a.json", json), ("a.yaml", yaml)] {
        let Ok(Document::Railway(read)) = parse_document(name, &text) else {
            panic!("{name} is a railway");
        };
        assert_eq!(read.data, railway.data);
    }
    let json = serde_json::to_string_pretty(timetable.timetable.as_ref()).unwrap();
    let yaml = timetable.timetable.to_yaml().unwrap();
    for (name, text) in [("a.json", json), ("a.yaml", yaml)] {
        let Ok(Document::Timetable(read)) = parse_document(name, &text) else {
            panic!("{name} is a timetable");
        };
        assert_eq!(read.timetable, timetable.timetable);
    }
}

#[test]
fn says_which_file_is_wrong_and_why() {
    let said = |name: &str, text: &str| parse_document(name, text).unwrap_err().to_string();
    assert_eq!(said("a.json", "{"), "a.json: File is not valid JSON.");
    assert_eq!(said("a.yaml", "a: ["), "a.yaml: File is not valid YAML.");
    assert_eq!(
        said("a.yaml", "version: 9"),
        "a.yaml: Unsupported map version: 9 (expected 1)."
    );
    assert!(said("a.yaml", "services: []").starts_with("a.yaml: Unsupported timetable version"));
}

#[test]
fn opens_files_from_disk() {
    let folder = std::env::temp_dir().join(format!("rail-documents-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("railway.yaml");
    std::fs::write(&path, TUTORIAL.railway).unwrap();
    assert_eq!(open_railway(&path).unwrap().name, "railway.yaml");
    assert!(matches!(read_document(&path), Ok(Document::Railway(_))));
    assert!(open_timetable(&path).is_err());
    let missing = open_railway(&folder.join("gone.yaml")).unwrap_err();
    assert!(
        missing
            .to_string()
            .starts_with("gone.yaml: The file could not be read.")
    );
    assert!(open_railway(&folder).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The tutorial with one piece of track taken out of the middle of its line.
fn broken() -> RailMap {
    let (railway, _) = tutorial();
    let mut data = railway.data.as_ref().clone();
    let middle = data.tracks.len() / 2;
    data.tracks.remove(middle);
    RailMap::from_serialized(&data).unwrap()
}

#[test]
fn asks_for_the_railway_first_then_services_then_no_errors() {
    let (railway, timetable) = tutorial();
    let empty = create_empty_timetable(0.0);
    let said = |map: &RailMap, timetable: &Timetable| {
        check_operate(map, timetable).map_err(|blocked| blocked.notice(AppMode::Operate))
    };
    assert_eq!(
        said(&RailMap::new(), &empty),
        Err("Operate is locked — Build a railway first".to_owned())
    );
    assert_eq!(
        check_operate(&broken(), &empty),
        Err(OperateBlocked::Unfinished)
    );
    assert_eq!(
        said(&railway.map, &empty),
        Err("Operate is locked — Write a timetable first".to_owned())
    );
    let mut twice = timetable.timetable.as_ref().clone();
    twice.services.push(twice.services[0].clone());
    assert_eq!(
        said(&railway.map, &twice),
        Err("Operate is locked — Fix the timetable's errors first".to_owned())
    );
}

#[test]
fn refuses_more_runs_than_a_session_can_hold() {
    let (railway, timetable) = tutorial();
    let mut huge = timetable.timetable.as_ref().clone();
    let repeat = |count| {
        Some(Repeat {
            interval_minutes: 1.0,
            headcode_increment: 0,
            count,
        })
    };
    huge.services[0].repeat = repeat(MAX_RUNS as i64);
    assert_eq!(
        check_operate(&railway.map, &huge),
        Err(OperateBlocked::TooManyRuns(MAX_RUNS + 1))
    );
    huge.services[0].repeat = repeat(i64::MAX);
    huge.services.push(huge.services[0].clone());
    assert_eq!(run_total(&huge), u64::MAX);
    assert_eq!(
        OperateBlocked::TooManyRuns(20_001).to_string(),
        "The timetable has 20001 runs in all, and at most 20,000 can be operated"
    );
}

#[test]
fn names_the_fault_that_stops_the_tracks_being_joined() {
    let (railway, _) = tutorial();
    let report = connectivity_report(&railway.map);
    assert_eq!(connection_problem(&railway.map, &report), None);
    let empty = RailMap::new();
    assert_eq!(
        connection_problem(&empty, &connectivity_report(&empty)),
        Some("place some track first".to_owned())
    );
    let broken = broken();
    let said = connection_problem(&broken, &connectivity_report(&broken)).unwrap();
    assert!(said.contains("open end (first at "), "{said}");
}

#[test]
fn describes_how_finished_a_railway_is() {
    let pill = |map: &RailMap, shown| describe_connectivity(map, &connectivity_report(map), shown);
    assert_eq!(pill(&RailMap::new(), None).label, "No tracks");
    let (railway, _) = tutorial();
    let complete = pill(&railway.map, None);
    assert!(complete.label.ends_with(" tracks · complete"));
    assert_eq!(complete.tone, ConnectivityTone::Complete);

    let broken = broken();
    let cells = problem_cells(&broken, &connectivity_report(&broken));
    let first = pill(&broken, None);
    assert_eq!(first.tone, ConnectivityTone::Warning);
    assert!(first.label.contains("with open ends"), "{}", first.label);
    assert!(first.label.contains(" · first at ("), "{}", first.label);
    let shown = pill(&broken, cells.last().copied()).label;
    let place = format!("place {0} of {0} at", cells.len());
    assert!(shown.contains(&place), "{shown}");
    let fixed = pill(&broken, Some(Cell { gx: -999, gy: -999 })).label;
    assert_eq!(fixed, first.label);
}
