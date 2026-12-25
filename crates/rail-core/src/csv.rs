//! Comma separated values, as a spreadsheet opens them.

/// why: without it, Excel misreads accented letters.
const BYTE_ORDER_MARK: char = '\u{feff}';

fn cell(value: &str) -> String {
    // why: a spreadsheet runs a cell that starts like this as a formula, and a shared timetable may be written by a stranger.
    let formula = value.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']);
    let text = if formula {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    // why: Excel splits at semicolons instead of commas in some countries, so they are quoted too.
    if text.contains(['"', ',', ';', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

pub fn to_csv(rows: &[Vec<String>]) -> String {
    let mut csv = String::from(BYTE_ORDER_MARK);
    for row in rows {
        let cells: Vec<String> = row.iter().map(|value| cell(value)).collect();
        csv.push_str(&cells.join(","));
        csv.push_str("\r\n");
    }
    csv
}

#[cfg(test)]
mod tests;
