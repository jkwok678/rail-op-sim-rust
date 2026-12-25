//! Writes what many timetables export: `export_timetables <jobs.jsonl>`.
//!
//! Each line is `{"railway": path}`, or a timetable for the last railway named, as `{"file": path}` or
//! `{"timetable": {...}}`, with `"within": [[arrivals, departures], ...]`. A timetable gets one line of JSON.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::ExitCode;
use std::time::Instant;

use rail_core::map::RailMap;
use rail_core::timetable::{
    ClashRanges, Timetable, analyse_timetable, describe_cell, timetable_analysis_file,
    timetable_spreadsheet, timetable_text_list,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Job {
    railway: Option<String>,
    file: Option<String>,
    timetable: Option<Timetable>,
    #[serde(default)]
    within: Vec<(u32, u32)>,
}

fn run(jobs: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut map = RailMap::new();
    for line in BufReader::new(std::fs::File::open(jobs)?).lines() {
        let job: Job = serde_json::from_str(&line?)?;
        if let Some(path) = job.railway {
            map = RailMap::from_yaml(&std::fs::read_to_string(path)?)?;
            continue;
        }
        let timetable = match (&job.file, job.timetable) {
            (Some(path), _) => Timetable::from_yaml(&std::fs::read_to_string(path)?)?,
            (None, Some(timetable)) => timetable,
            (None, None) => return Err("a job with nothing to do".into()),
        };
        let lookup = |cell| describe_cell(&map, cell);
        let mut analysis_files = Vec::new();
        for (arrivals, departures) in job.within {
            let within = ClashRanges {
                arrivals,
                departures,
            };
            let started = Instant::now();
            let analysis = analyse_timetable(&timetable, &map, within);
            if let Some(path) = &job.file {
                eprintln!("analysed {path} in {:?}", started.elapsed());
            }
            analysis_files.push(timetable_analysis_file(&analysis, &timetable));
        }
        serde_json::to_writer(
            &mut out,
            &json!({
                "textList": timetable_text_list(&timetable, &lookup),
                "spreadsheet": timetable_spreadsheet(&timetable, &lookup),
                "analysisFiles": analysis_files,
            }),
        )?;
        writeln!(out)?;
    }
    Ok(out.flush()?)
}

fn main() -> ExitCode {
    let Some(jobs) = std::env::args().nth(1) else {
        eprintln!("usage: export_timetables <jobs.jsonl>");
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
