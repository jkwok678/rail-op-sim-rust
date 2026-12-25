//! Checks and converts railway files.

use std::path::Path;
use std::process::ExitCode;

use rail_cli::replay;
use rail_core::map::RailMap;
use rail_core::railos::{
    convert_railos_railway, convert_railos_timetable, decode_railos_text, encode_railos_text,
    write_railos_timetable,
};
use rail_core::timetable::{
    Timetable, TimetableIssue, has_errors, parse_timetable, validate_timetable,
};

const USAGE: &str = "usage: rail-cli check <railway.yaml> [<timetable.yaml>] | rail-cli convert <in.yaml> <out.yaml> | rail-cli import-rly <in.rly> <out.yaml|json> | rail-cli import-ttb <in.ttb> <out.yaml|json> | rail-cli export-ttb <in.yaml|json> <out.ttb> | rail-cli replay [--no-view] [--time] <recording.json.gz>...";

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

fn is_json_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
}

fn print_warnings(path: &str, warnings: &[String]) {
    for warning in warnings {
        eprintln!("warning: {path}: {warning}");
    }
}

fn import_rly(input: &str, output: &str) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|error| format!("{input}: {error}"))?;
    let text = decode_railos_text(&bytes);
    let result = convert_railos_railway(&text, &[]).map_err(|error| format!("{input}: {error}"))?;
    print_warnings(input, &result.warnings);
    let serialized = if is_json_path(output) {
        serde_json::to_string_pretty(&result.map.to_serialized())
            .map_err(|error| format!("{input}: {error}"))?
    } else {
        result
            .map
            .to_yaml()
            .map_err(|error| format!("{input}: {error}"))?
    };
    std::fs::write(output, serialized).map_err(|error| format!("{output}: {error}"))
}

fn import_ttb(input: &str, output: &str) -> Result<(), String> {
    let bytes = std::fs::read(input).map_err(|error| format!("{input}: {error}"))?;
    let text = decode_railos_text(&bytes);
    let title = Path::new(input)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty());
    let result =
        convert_railos_timetable(&text, title).map_err(|error| format!("{input}: {error}"))?;
    print_warnings(input, &result.warnings);
    let serialized = if is_json_path(output) {
        serde_json::to_string_pretty(&result.timetable)
            .map_err(|error| format!("{input}: {error}"))?
    } else {
        result
            .timetable
            .to_yaml()
            .map_err(|error| format!("{input}: {error}"))?
    };
    std::fs::write(output, serialized).map_err(|error| format!("{output}: {error}"))
}

fn export_ttb(input: &str, output: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(input).map_err(|error| format!("{input}: {error}"))?;
    let timetable = if is_json_path(input) {
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|error| format!("{input}: {error}"))?;
        parse_timetable(value).map_err(|error| format!("{input}: {error}"))?
    } else {
        Timetable::from_yaml(&text).map_err(|error| format!("{input}: {error}"))?
    };
    let written = write_railos_timetable(&timetable);
    print_warnings(input, &written.warnings);
    let bytes = encode_railos_text(&written.text);
    std::fs::write(output, bytes).map_err(|error| format!("{output}: {error}"))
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
        ["import-rly", input, output] => import_rly(input, output),
        ["import-ttb", input, output] => import_ttb(input, output),
        ["export-ttb", input, output] => export_ttb(input, output),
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
