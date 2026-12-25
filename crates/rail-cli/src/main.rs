//! Checks and converts railway files.

use std::process::ExitCode;

use rail_cli::replay;
use rail_core::map::RailMap;
use rail_core::timetable::{Timetable, TimetableIssue, has_errors, validate_timetable};

const USAGE: &str = "usage: rail-cli check <railway.yaml> [<timetable.yaml>] | rail-cli convert <in.yaml> <out.yaml> | rail-cli replay [--no-view] [--time] <recording.json.gz>...";

fn load(path: &str) -> Result<RailMap, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    RailMap::from_yaml(&text).map_err(|error| format!("{path}: {error}"))
}

fn check(path: &str) -> Result<RailMap, String> {
    let map = load(path)?;
    println!(
        "{path}: {} tracks, {} named locations, {} concourses, {} parapets, {} texts, {} pictures",
        map.total_track(),
        map.named_locations().count(),
        map.concourses().count(),
        map.parapets().count(),
        map.texts().count(),
        map.pictures().count(),
    );
    Ok(map)
}

/// An issue on one line, naming the service and the action, counted from one, that it is about.
fn issue_line(issue: &TimetableIssue) -> String {
    let service = issue.service_ref.as_deref().unwrap_or_default();
    let place = match (&issue.service_ref, issue.action_index) {
        (None, _) => String::new(),
        (Some(_), None) => format!("{service:?}: "),
        (Some(_), Some(index)) => format!("{service:?} action {}: ", index + 1),
    };
    let message = issue.message.replace(['\n', '\r'], " ");
    format!("{}: {place}{message} [{}]", issue.severity, issue.code)
}

fn check_timetable(railway: &str, path: &str) -> Result<(), String> {
    let map = check(railway)?;
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let timetable = Timetable::from_yaml(&text).map_err(|error| format!("{path}: {error}"))?;
    let issues = validate_timetable(&timetable, Some(&map));
    println!(
        "{path}: {} services, {} issues",
        timetable.services.len(),
        issues.len()
    );
    for issue in &issues {
        println!("{}", issue_line(issue));
    }
    if has_errors(&issues) {
        return Err(format!("{path}: this timetable cannot run"));
    }
    Ok(())
}

fn convert(input: &str, output: &str) -> Result<(), String> {
    let text = load(input)?
        .to_yaml()
        .map_err(|error| format!("{input}: {error}"))?;
    std::fs::write(output, text).map_err(|error| format!("{output}: {error}"))
}

fn misused() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["check", path] => check(path).map(drop),
        ["check", railway, timetable] => check_timetable(railway, timetable),
        ["convert", input, output] => convert(input, output),
        ["replay", files @ ..] => match replay::command(files) {
            Some(true) => Ok(()),
            Some(false) => Err("not every recording matches".to_owned()),
            None => return misused(),
        },
        _ => return misused(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
