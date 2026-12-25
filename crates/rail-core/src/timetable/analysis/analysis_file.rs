//! The analysis, laid out as RailOS writes its file.

use indexmap::{IndexMap, IndexSet};

use super::TimetableAnalysis;
use super::clashes::ClashCheck;
use super::directions::DirectionCheck;
use super::occupancy::OccupancyRow;
use crate::csv::to_csv;
use crate::timetable::{Timetable, action_time, format_sim_time};

struct FileSection {
    about: Vec<String>,
    /// why: RailOS spreads its column titles over two rows.
    columns: Vec<Vec<String>>,
    rows: Vec<Vec<String>>,
    /// why: ends "Nothing to report for ...".
    subject: &'static str,
}

fn owned(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|&cell| cell.to_owned()).collect()
}

fn starred(star: bool, location: &str) -> String {
    if star {
        format!("* {location}")
    } else {
        location.to_owned()
    }
}

struct ClashWords {
    title: &'static str,
    subject: &'static str,
    verb: &'static str,
    time: &'static str,
    code: &'static str,
}

fn clash_section(
    check: &ClashCheck,
    run_name: &impl Fn(&str, i64) -> String,
    words: ClashWords,
) -> FileSection {
    let ClashWords {
        title,
        subject,
        verb,
        time,
        code,
    } = words;
    let within = check.within_minutes;
    let s = if within == 1 { "" } else { "s" };
    let services = format!(
        "Services {verb} within {within} minute{s} with their {time} times and {code} codes"
    );
    FileSection {
        about: vec![
            format!(
                "{title} & pass analysis: an asterisk means that the number of same {code} code {subject} and passes is equal to or greater than the number of platforms."
            ),
            format!(
                "If the total number of {subject} and passes at the same time exceeds the number of platforms the 'Trains present at location analysis' will show an asterisk."
            ),
        ],
        columns: vec![
            owned(&["Location", "Number of", "Number of", &services]),
            owned(&["", "Platforms", "Trains"]),
        ],
        rows: check
            .rows
            .iter()
            .map(|row| {
                let mut cells = vec![
                    starred(row.full, &row.location),
                    row.platforms.to_string(),
                    row.trains.len().to_string(),
                ];
                for train in &row.trains {
                    cells.extend([
                        run_name(&train.reference, train.run),
                        format_sim_time(train.time, false),
                        train.letter.clone(),
                    ]);
                }
                cells
            })
            .collect(),
        subject,
    }
}

fn stretch_text(row: &OccupancyRow) -> String {
    let from = format_sim_time(row.from, false);
    let time = if row.from == row.to {
        from
    } else {
        format!("{from} to {}", format_sim_time(row.to, false))
    };
    match row.trains.iter().filter(|train| train.remains_here).count() {
        0 => time,
        1 => format!("{time} (1 remains here)"),
        staying => format!("{time} ({staying} remain here)"),
    }
}

fn occupancy_section(
    rows: &[OccupancyRow],
    run_name: &impl Fn(&str, i64) -> String,
) -> FileSection {
    FileSection {
        about: owned(&[
            "Trains present at location analysis: an asterisk means that the number of trains at the location is greater than the number of platforms.",
        ]),
        columns: vec![
            owned(&[
                "Location",
                "Number of",
                "Number of",
                "Time",
                "Services at the location at that time",
            ]),
            owned(&["", "Platforms", "Trains"]),
        ],
        rows: rows
            .iter()
            .map(|row| {
                let mut cells = vec![
                    starred(row.overfull, &row.location),
                    row.platforms.to_string(),
                    row.trains.len().to_string(),
                    stretch_text(row),
                ];
                cells.extend(
                    row.trains
                        .iter()
                        .map(|train| run_name(&train.reference, train.run)),
                );
                cells
            })
            .collect(),
        subject: "trains at locations",
    }
}

/// why: one row for each finding, where RailOS prints the whole journey with a mark beside the action.
fn direction_sections(analysis: &TimetableAnalysis, timetable: &Timetable) -> Vec<FileSection> {
    // why: the last of two services with one reference, as the web app looks them up.
    let by_ref: IndexMap<&str, _> = timetable
        .services
        .iter()
        .map(|service| (service.reference.as_str(), service))
        .collect();
    let section = |check, subject, about: &[&str]| FileSection {
        about: owned(about),
        columns: vec![owned(&["Service", "Time", "Location"])],
        rows: analysis
            .directions
            .iter()
            .filter(|finding| finding.check == check)
            .map(|finding| {
                let time = by_ref
                    .get(finding.reference.as_str())
                    .and_then(|service| service.actions.get(finding.action_index))
                    .and_then(action_time);
                vec![
                    finding.reference.clone(),
                    time.map(|time| format_sim_time(time, false))
                        .unwrap_or_default(),
                    finding.location.clone().unwrap_or_default(),
                ]
            })
            .collect(),
        subject,
    };
    vec![
        section(
            DirectionCheck::StartsFacingBuffers,
            "train facing directions",
            &[
                "Train facing direction on creation analysis: services facing buffers on creation with no immediate change of direction.",
            ],
        ),
        section(
            DirectionCheck::ChangeMayBeMissing,
            "missing changes of direction",
            &[
                "Possibly missing changes of direction: the location is visited twice with no change of direction between.",
                "These should be checked to see if there is a good reason for leaving the change out.",
            ],
        ),
        section(
            DirectionCheck::ChangeMayBeUnneeded,
            "questionable changes of direction",
            &[
                "Questionable change of direction analysis: no location is visited both before and after the change, not counting where it happens.",
                "These are probably valid for movements to and from depots but all should be checked.",
            ],
        ),
    ]
}

fn section_rows(section: FileSection) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = section.about.into_iter().map(|line| vec![line]).collect();
    rows.push(Vec::new());
    rows.extend(section.columns);
    rows.push(Vec::new());
    if section.rows.is_empty() {
        rows.push(vec![format!("Nothing to report for {}", section.subject)]);
    } else {
        rows.extend(section.rows);
    }
    rows.extend([Vec::new(), Vec::new()]);
    rows
}

/// why: the layout of RailOS's analysis file. Its railway title is left out, as our railways have none, and so is the pointer to its manual.
pub fn timetable_analysis_file(analysis: &TimetableAnalysis, timetable: &Timetable) -> String {
    let repeating: IndexSet<&str> = timetable
        .services
        .iter()
        .filter(|service| service.repeat.is_some_and(|repeat| repeat.count != 0))
        .map(|service| service.reference.as_str())
        .collect();
    let run_name = |reference: &str, run: i64| {
        if !repeating.contains(reference) {
            reference.to_owned()
        } else if run == 0 {
            format!("{reference} (First service)")
        } else {
            format!("{reference} (Repeat {run})")
        }
    };
    let title = timetable
        .title
        .as_deref()
        .filter(|title| !title.is_empty())
        .map(|title| format!(" for timetable: '{title}'"))
        .unwrap_or_default();
    // why: in RailOS's order.
    let sections = [
        clash_section(
            &analysis.arrivals,
            &run_name,
            ClashWords {
                title: "Arrival",
                subject: "arrivals",
                verb: "arriving",
                time: "arrival",
                code: "approach",
            },
        ),
        clash_section(
            &analysis.departures,
            &run_name,
            ClashWords {
                title: "Departure",
                subject: "departures",
                verb: "departing",
                time: "departure",
                code: "exit",
            },
        ),
        occupancy_section(&analysis.occupancy, &run_name),
    ];
    let mut rows = vec![
        vec![format!("Timetable analysis{title}")],
        Vec::new(),
        Vec::new(),
    ];
    for section in sections
        .into_iter()
        .chain(direction_sections(analysis, timetable))
    {
        rows.extend(section_rows(section));
    }
    to_csv(&rows)
}
