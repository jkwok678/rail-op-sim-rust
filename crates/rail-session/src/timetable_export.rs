//! The names of the files a timetable is exported to.

use crate::file_stamp::file_safe;

/// The `contents` of a text list or a spreadsheet.
pub const TIMETABLE_CONTENTS: &str = "Timetable";
/// The `contents` of an analysis file.
pub const ANALYSIS_CONTENTS: &str = "Conflict Analysis";

/// why: RailOS names it `Timetable dd-mm-yyyy hh.nn.ss; Railway; Timetable.txt`. Our railways have no title.
pub fn export_file_name(
    title: Option<&str>,
    extension: &str,
    contents: &str,
    stamp: &str,
) -> String {
    let name = file_safe(title.unwrap_or_default());
    let separator = if name.is_empty() { "" } else { "; " };
    format!("{contents} {stamp}{separator}{name}.{extension}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: &str = "05-12-2026 09.04.07";

    #[test]
    fn names_an_export_as_railos_does() {
        for (title, extension, contents, expected) in [
            (
                Some("Mon/Fri"),
                "txt",
                TIMETABLE_CONTENTS,
                "Timetable 05-12-2026 09.04.07; Mon-Fri.txt",
            ),
            (
                Some(""),
                "txt",
                TIMETABLE_CONTENTS,
                "Timetable 05-12-2026 09.04.07.txt",
            ),
            (
                None,
                "csv",
                TIMETABLE_CONTENTS,
                "Timetable 05-12-2026 09.04.07.csv",
            ),
            (
                Some("Caf\u{e9}"),
                "csv",
                TIMETABLE_CONTENTS,
                "Timetable 05-12-2026 09.04.07; Caf\u{e9}.csv",
            ),
            (
                Some("Sunday"),
                "csv",
                ANALYSIS_CONTENTS,
                "Conflict Analysis 05-12-2026 09.04.07; Sunday.csv",
            ),
        ] {
            assert_eq!(
                export_file_name(title, extension, contents, STAMP),
                expected
            );
        }
    }
}
