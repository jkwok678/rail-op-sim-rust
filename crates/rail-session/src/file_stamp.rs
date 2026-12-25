//! The time written in a file's name, and titles made safe to put there.

/// A moment on the player's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileTime {
    pub year: i16,
    pub month: i8,
    pub day: i8,
    pub hour: i8,
    pub minute: i8,
    pub second: i8,
}

impl FileTime {
    /// Now, in the player's own time zone.
    pub fn now() -> Self {
        let now = jiff::ZonedDateTime::now();
        Self {
            year: now.year(),
            month: now.month(),
            day: now.day(),
            hour: now.hour(),
            minute: now.minute(),
            second: now.second(),
        }
    }
}

/// why: RailOS's `dd-mm-yyyy hh.nn.ss`, which avoids the characters Windows refuses in a file name.
pub fn file_stamp(at: &FileTime) -> String {
    let FileTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = *at;
    format!("{day:02}-{month:02}-{year} {hour:02}.{minute:02}.{second:02}")
}

/// why: the characters Windows refuses in a file name, since RailOS runs there.
pub(crate) fn replace_refused(title: &str) -> String {
    let refused = |c: char| {
        matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    };
    title
        .chars()
        .map(|c| if refused(c) { '-' } else { c })
        .collect()
}

/// A title as a file's name, or part of one. It may come out empty.
pub fn file_safe(title: &str) -> String {
    let replaced = replace_refused(title);
    let blank = |c: char| c == '\u{feff}' || c.is_whitespace();
    let name = replaced
        .trim_start_matches(blank)
        .trim_end_matches(|c: char| c == '.' || blank(c));
    not_a_device(name)
}

/// why: Windows opens a device instead of a file for these names, whatever extension follows them.
fn not_a_device(name: &str) -> String {
    let (stem, rest) = name.split_at(name.find('.').unwrap_or(name.len()));
    let bare = stem.trim_end().to_ascii_uppercase();
    let numbered = bare
        .strip_prefix("COM")
        .or_else(|| bare.strip_prefix("LPT"))
        .is_some_and(|n| {
            let mut digits = n.chars();
            matches!(digits.next(), Some('0'..='9' | '¹' | '²' | '³')) && digits.next().is_none()
        });
    if numbered || matches!(bare.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        format!("{stem}-{rest}")
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests;
