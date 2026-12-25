//! RailOS's chronological timetable.

use super::locations::CellInfo;
use super::time::format_sim_time;
use super::types::{Cell, Timetable};
use super::working_lines::working_lines;
use super::workings::workings_of;

/// why: RailOS heads both its list and its spreadsheet with this line. Its railway title is left out, as our railways have none.
pub fn list_heading(timetable: &Timetable) -> String {
    let title = timetable
        .title
        .as_deref()
        .filter(|title| !title.is_empty())
        .map(|title| format!("Timetable: {title};  "))
        .unwrap_or_default();
    format!(
        "{title}Start time: {}",
        format_sim_time(timetable.start_time, false)
    )
}

/// why: the layout of RailOS's chronological timetable. The sort keeps list order for lines at one time.
pub fn timetable_text_list(timetable: &Timetable, lookup: &impl Fn(Cell) -> CellInfo) -> String {
    let mut lines = Vec::new();
    for working in workings_of(timetable) {
        for line in working_lines(&working, lookup) {
            let mut text = format!(
                "{} {} {}",
                format_sim_time(line.time, false),
                working.headcode,
                line.words
            );
            if let Some(other) = line.other_headcode {
                text.push(' ');
                text.push_str(&other);
            }
            lines.push((line.time, text));
        }
    }
    lines.sort_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut list = format!("{}\n\n", list_heading(timetable));
    for (_, text) in lines {
        list.push_str(&text);
        list.push('\n');
    }
    list
}

#[cfg(test)]
mod tests;
