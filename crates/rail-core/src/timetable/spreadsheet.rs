//! RailOS's formatted timetable, as a spreadsheet.

use super::locations::CellInfo;
use super::text_list::list_heading;
use super::time::format_sim_time;
use super::types::{Cell, Service, Timetable};
use super::working_lines::{WorkingLine, working_lines};
use super::workings::{Working, workings_of};
use crate::csv::to_csv;
use crate::js;

/// why: as RailOS, which leaves out a figure of nought, and describes no train that has no description.
fn train_text(service: &Service) -> String {
    let description = service.description.as_deref().unwrap_or_default();
    let Some(train) = service.train.filter(|_| !description.is_empty()) else {
        return description.to_owned();
    };
    let figures = [
        (train.mass_tonnes, "Mass ", "Te"),
        (train.power_kw, "Power ", "kW"),
        (train.brake_force_tonnes, "Brake force ", "Te"),
        (train.max_speed_kmh, "Maximum speed ", " km/h"),
    ];
    let mut text = description.to_owned();
    for (value, before, after) in figures {
        if value > 0.0 {
            let whole = js::number_to_string(js::round(value));
            text.push_str(&format!("; {before}{whole}{after}"));
        }
    }
    text
}

fn time_text(line: &WorkingLine) -> String {
    let at = format_sim_time(line.time, false);
    if line.ends_shuttle {
        return format!("End at {at}");
    }
    match line.other_headcode.as_deref() {
        Some(other) if !other.is_empty() => format!("{other} at {at}"),
        _ => at,
    }
}

fn service_rows(
    service: &Service,
    runs: &[Working<'_>],
    lookup: &impl Fn(Cell) -> CellInfo,
) -> Vec<Vec<String>> {
    let columns: Vec<Vec<WorkingLine>> =
        runs.iter().map(|run| working_lines(run, lookup)).collect();
    let headcodes = std::iter::once(String::new()).chain(runs.iter().map(|r| r.headcode.clone()));
    let mut rows = vec![vec![train_text(service)], headcodes.collect(), Vec::new()];
    for (row, first) in columns.first().into_iter().flatten().enumerate() {
        let times = columns
            .iter()
            .map(|lines| lines.get(row).map(time_text).unwrap_or_default());
        rows.push(std::iter::once(first.words.clone()).chain(times).collect());
    }
    rows.extend([Vec::new(), Vec::new()]);
    rows
}

/// why: the layout of RailOS's formatted timetable, with services in list order and a column for each run.
pub fn timetable_spreadsheet(timetable: &Timetable, lookup: &impl Fn(Cell) -> CellInfo) -> String {
    let workings = workings_of(timetable);
    let mut rows = vec![vec![list_heading(timetable)], Vec::new()];
    // why: the workings come in the order of the services, so each service's runs are the next ones.
    let mut rest = workings.as_slice();
    for service in &timetable.services {
        let count = rest
            .iter()
            .take_while(|run| std::ptr::eq(run.service, service))
            .count();
        let (runs, after) = rest.split_at(count);
        rows.extend(service_rows(service, runs, lookup));
        rest = after;
    }
    to_csv(&rows)
}

#[cfg(test)]
mod tests;
