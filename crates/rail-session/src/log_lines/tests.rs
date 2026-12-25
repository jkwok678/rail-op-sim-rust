use super::*;

#[test]
fn puts_the_newest_warning_first() {
    let warnings = [(1, "old"), (2, "new")].map(|(seq, text)| ScreenWarning {
        seq,
        text: text.to_owned(),
    });
    let rows = warning_rows(&warnings);
    let shown: Vec<_> = rows.iter().map(|r| (r.text.as_str(), r.newest)).collect();
    assert_eq!(shown, [("new", true), ("old", false)]);
    assert_eq!(
        rows.first().map(|r| r.remove_label.as_str()),
        Some("Remove warning: new")
    );
}

#[test]
fn colours_lines_by_level() {
    let tones = [LogLevel::Info, LogLevel::Warning, LogLevel::Error].map(line_tone);
    assert_eq!(tones, [LineTone::Plain, LineTone::Warning, LineTone::Error]);
}
