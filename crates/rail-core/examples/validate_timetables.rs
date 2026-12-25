//! Validates many timetables: `validate_timetables <jobs.jsonl>`.
//!
//! Each line is `{"railway": path}` or `{"timetable": {...}}`. A timetable is judged alone and against the last railway
//! named, and gets one line of JSON: the two lists of issues.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::ExitCode;

use rail_core::map::RailMap;
use rail_core::timetable::{
    Timetable, validate_timetable_against_map, validate_timetable_structure,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Job {
    Railway(String),
    Timetable(Timetable),
}

fn run(jobs: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut map = RailMap::new();
    for line in BufReader::new(std::fs::File::open(jobs)?).lines() {
        match serde_json::from_str(&line?)? {
            Job::Railway(path) => map = RailMap::from_yaml(&std::fs::read_to_string(path)?)?,
            Job::Timetable(timetable) => {
                let issues = [
                    validate_timetable_structure(&timetable),
                    validate_timetable_against_map(&timetable, &map),
                ];
                serde_json::to_writer(&mut out, &issues)?;
                writeln!(out)?;
            }
        }
    }
    Ok(out.flush()?)
}

fn main() -> ExitCode {
    let Some(jobs) = std::env::args().nth(1) else {
        eprintln!("usage: validate_timetables <jobs.jsonl>");
        return ExitCode::from(2);
    };
    match run(&jobs) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
