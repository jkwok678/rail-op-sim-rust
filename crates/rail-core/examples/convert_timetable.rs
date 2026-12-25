//! Loads a timetable file and saves it again: `convert_timetable <in.yaml> <out.yaml>`.

use std::process::ExitCode;

use rail_core::timetable::Timetable;

fn convert(input: &str, output: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(input).map_err(|error| error.to_string())?;
    let timetable = Timetable::from_yaml(&text).map_err(|error| error.to_string())?;
    let saved = timetable.to_yaml().map_err(|error| error.to_string())?;
    std::fs::write(output, saved).map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let result = match (arguments.next(), arguments.next()) {
        (Some(input), Some(output)) => convert(&input, &output),
        _ => Err("usage: convert_timetable <in.yaml> <out.yaml>".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
