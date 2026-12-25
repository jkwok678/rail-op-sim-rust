//! Checks and converts railway files.

use std::process::ExitCode;

use rail_core::map::RailMap;

const USAGE: &str = "usage: rail-cli check <file> | rail-cli convert <in.yaml> <out.yaml>";

fn load(path: &str) -> Result<RailMap, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    RailMap::from_yaml(&text).map_err(|error| format!("{path}: {error}"))
}

fn check(path: &str) -> Result<(), String> {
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
    Ok(())
}

fn convert(input: &str, output: &str) -> Result<(), String> {
    let text = load(input)?
        .to_yaml()
        .map_err(|error| format!("{input}: {error}"))?;
    std::fs::write(output, text).map_err(|error| format!("{output}: {error}"))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["check", path] => check(path),
        ["convert", input, output] => convert(input, output),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
