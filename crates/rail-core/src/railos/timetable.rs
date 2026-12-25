//! Parsing RailOS `.ttb` timetable files into `Timetable`.
//!
//! why: a .ttb names cells and locations, not track, so it converts alone and is checked later against whichever railway it lands on.

use indexmap::{IndexMap, IndexSet};

use super::characters::{is_js_space, map_delimiters};
use super::railway::{InvalidRailosFileError, railos_cell};
use crate::js;
use crate::timetable::{
    Action, Cell, ChangeDescription, ChangeDirection, ChangeMaxSpeed, FinishExit, FinishJoin,
    FinishNewService, FinishRemainHere, FinishShuttleNewService, FinishShuttleRemainHere,
    FinishToShuttle, JoinedBy, Pass, Repeat, SERIALIZED_TIMETABLE_VERSION, Service, ServiceRef,
    SimTime, Split, StartFromShuttle, StartFromSplit, StartNew, StartNewService, StartNewShuttle,
    StartShuttle, Stop, Timetable, TimetableEntry, TrainSpec, unique_ref, with_entries,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RailosTimetableResult {
    pub timetable: Timetable,
    pub warnings: Vec<String>,
}

pub const RAILOS_COMMANDS: &[&str] = &[
    "Snt", "Sfs", "Sns", "Sns-fsh", "Snt-sh", "Sns-sh", "pas", "jbo", "fsp", "rsp", "cdt", "dsc",
    "cms", "Fns", "Fjo", "Fer", "Frh-sh", "Fns-sh", "F-nshs", "Frh",
];

fn is_railos_command(word: &str) -> bool {
    RAILOS_COMMANDS.contains(&word)
}

fn strip_spaces(s: &str) -> String {
    map_delimiters(js::trim(s), |ch, out| out.push(ch))
}

/// Matches `/^(\d\d):([0-5]\d)/`.
fn time_of(s: &str) -> Option<SimTime> {
    let bytes = s.as_bytes();
    let [h0, h1, b':', m0, m1, ..] = bytes else {
        return None;
    };
    if !h0.is_ascii_digit()
        || !h1.is_ascii_digit()
        || !(b'0'..=b'5').contains(m0)
        || !m1.is_ascii_digit()
    {
        return None;
    }
    let hours = u32::from(h0 - b'0') * 10 + u32::from(h1 - b'0');
    let minutes = u32::from(m0 - b'0') * 10 + u32::from(m1 - b'0');
    Some(f64::from(hours * 3600 + minutes * 60))
}

/// Matches JavaScript `Number(text)` with finiteness and non-empty check.
///
/// why: Number() turns "abc" into NaN and "" into 0, which the timetable schema would refuse or misread; this skips the entry instead.
fn number_field(text: Option<&str>, what: &str) -> Result<f64, String> {
    let raw = text.unwrap_or("");
    let trimmed = js::trim(raw);
    if trimmed.is_empty() {
        return Err(format!("{what} \"{raw}\" is not a number"));
    }
    // Reject Rust-only forms like "inf" or "nan" (case-insensitive) via is_finite.
    let parsed = trimmed.parse::<f64>().ok().filter(|n| n.is_finite());
    parsed.ok_or_else(|| format!("{what} \"{raw}\" is not a number"))
}

fn whole_i64_field(text: Option<&str>, what: &str) -> Result<i64, String> {
    let value = number_field(text, what)?;
    if value.fract() != 0.0 || value < i64::MIN as f64 || value > i64::MAX as f64 {
        return Err(format!(
            "{what} \"{}\" is not a whole number",
            text.unwrap_or("")
        ));
    }
    Ok(value as i64)
}

/// why: RailOS writes a negative coordinate as N, as in "57-N4".
fn cell_from_id(id: &str) -> Result<Cell, String> {
    let trimmed = js::trim(id);
    let parse_axis = |part: &str| -> Option<i32> {
        let (neg, digits) = match part.strip_prefix('N') {
            Some(rest) => (true, rest),
            None => (false, part),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mag = digits.parse::<i64>().ok()?;
        let signed = if neg { -mag } else { mag };
        i32::try_from(signed).ok()
    };
    let mut parts = trimmed.split('-');
    let (Some(h_part), Some(v_part), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!("bad element ID \"{id}\""));
    };
    let (Some(h), Some(v)) = (parse_axis(h_part), parse_axis(v_part)) else {
        return Err(format!("bad element ID \"{id}\""));
    };
    if v == i32::MIN {
        return Err(format!("bad element ID \"{id}\""));
    }
    Ok(railos_cell(h, v))
}

fn train_spec(parts: &[&str]) -> Result<Option<TrainSpec>, String> {
    if parts.len() < 7 {
        return Ok(None);
    }
    let n = |i: usize| number_field(parts.get(i).copied(), "train figure");
    let signaller_speed_kmh = if parts.len() > 7 { Some(n(7)?) } else { None };
    Ok(Some(TrainSpec {
        start_speed_kmh: n(2)?,
        max_speed_kmh: n(3)?,
        mass_tonnes: n(4)?,
        brake_force_tonnes: n(5)?,
        power_kw: n(6)?,
        signaller_speed_kmh,
    }))
}

/// why: two times are arrive then depart; a lone time is a departure until a location has been seen, then an arrival.
fn parse_stop(
    time: SimTime,
    rest: &str,
    seen_location: bool,
    warning: Option<bool>,
) -> Result<Action, String> {
    let second = time_of(rest);
    let after = if second.is_some() {
        rest.get(6..).unwrap_or("")
    } else {
        rest
    };
    let mut parts = after.split(';');
    let location = parts.next().unwrap_or("");
    let dwell = parts.next();
    if location.is_empty() {
        return Err(format!("missing location in \"{rest}\""));
    }
    let (arrive, depart) = match second {
        Some(depart_time) => (Some(time), Some(depart_time)),
        None if seen_location => (Some(time), None),
        None => (None, Some(time)),
    };
    let min_dwell_seconds = match dwell {
        Some(d) if !d.is_empty() => Some(number_field(Some(d), "dwell")?),
        _ => None,
    };
    Ok(Action::Stop(Stop {
        warning,
        location: location.to_owned(),
        arrive,
        depart,
        min_dwell_seconds,
    }))
}

fn start_cells(ids: &str) -> Result<(Cell, Cell), String> {
    let mut parts = ids.split(' ');
    let (Some(rear), Some(front)) = (parts.next(), parts.next()) else {
        return Err(format!("incomplete start cells \"{ids}\""));
    };
    if rear.is_empty() || front.is_empty() {
        return Err(format!("incomplete start cells \"{ids}\""));
    }
    Ok((cell_from_id(rear)?, cell_from_id(front)?))
}

/// why: RailOS writes AA-BB, the shares of mass and power that go with the new train. With none it halves both.
fn split_shares(field: &str) -> Result<(Option<f64>, Option<f64>), String> {
    if field.is_empty() {
        return Ok((None, None));
    }
    let mut parts = field.split('-');
    let (Some(mass_s), Some(power_s), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!(
            "split shares \"{field}\" are not a mass of 1 to 99% and a power of 0 to 100%"
        ));
    };
    let mass_ok = (1..=2).contains(&mass_s.len()) && mass_s.bytes().all(|b| b.is_ascii_digit());
    let power_ok = (1..=3).contains(&power_s.len()) && power_s.bytes().all(|b| b.is_ascii_digit());
    if !mass_ok || !power_ok {
        return Err(format!(
            "split shares \"{field}\" are not a mass of 1 to 99% and a power of 0 to 100%"
        ));
    }
    let mass = mass_s.parse::<u32>().ok().unwrap_or(0);
    let power = power_s.parse::<u32>().ok().unwrap_or(101);
    if mass < 1 || power > 100 {
        return Err(format!(
            "split shares \"{field}\" are not a mass of 1 to 99% and a power of 0 to 100%"
        ));
    }
    Ok((Some(f64::from(mass)), Some(f64::from(power))))
}

fn parse_command(
    word: &str,
    time: SimTime,
    third: Option<&str>,
    fourth: Option<&str>,
    warning: Option<bool>,
) -> Result<Action, String> {
    let third = third.unwrap_or("");
    let fourth = fourth.unwrap_or("");
    if word != "cdt" && third.is_empty() {
        return Err(format!("missing field in \"{word}\""));
    }
    if matches!(word, "Snt-sh" | "Sns-sh" | "Fns-sh") && fourth.is_empty() {
        return Err(format!("missing second field in \"{word}\""));
    }
    match word {
        "Snt" => {
            let (rear, front) = start_cells(third)?;
            Ok(Action::StartNew(StartNew {
                warning,
                time,
                rear,
                front,
                signaller_control: (fourth == "S").then_some(true),
            }))
        }
        "Sns" => Ok(Action::StartNewService(StartNewService {
            warning,
            time,
            from_ref: third.to_owned(),
        })),
        "Sfs" => Ok(Action::StartFromSplit(StartFromSplit {
            warning,
            time,
            from_ref: third.to_owned(),
        })),
        "pas" => Ok(Action::Pass(Pass {
            warning,
            time,
            location: third.to_owned(),
        })),
        "cdt" => Ok(Action::ChangeDirection(ChangeDirection { warning, time })),
        "dsc" => Ok(Action::ChangeDescription(ChangeDescription {
            warning,
            time,
            description: third.to_owned(),
        })),
        "cms" => Ok(Action::ChangeMaxSpeed(ChangeMaxSpeed {
            warning,
            time,
            max_speed_kmh: number_field(Some(third), "max speed")?,
        })),
        "fsp" => {
            let (mass_percent, power_percent) = split_shares(fourth)?;
            Ok(Action::FrontSplit(Split {
                warning,
                time,
                new_ref: third.to_owned(),
                mass_percent,
                power_percent,
            }))
        }
        "rsp" => {
            let (mass_percent, power_percent) = split_shares(fourth)?;
            Ok(Action::RearSplit(Split {
                warning,
                time,
                new_ref: third.to_owned(),
                mass_percent,
                power_percent,
            }))
        }
        "jbo" => Ok(Action::JoinedBy(JoinedBy {
            warning,
            time,
            other_ref: third.to_owned(),
        })),
        "Snt-sh" => {
            let (rear, front) = start_cells(third)?;
            Ok(Action::StartNewShuttle(StartNewShuttle {
                warning,
                time,
                rear,
                front,
                other_ref: fourth.to_owned(),
            }))
        }
        "Sns-sh" => Ok(Action::StartShuttle(StartShuttle {
            warning,
            time,
            from_ref: fourth.to_owned(),
            other_ref: third.to_owned(),
        })),
        "Sns-fsh" => Ok(Action::StartFromShuttle(StartFromShuttle {
            warning,
            time,
            from_ref: third.to_owned(),
        })),
        "F-nshs" => Ok(Action::FinishToShuttle(FinishToShuttle {
            warning,
            time,
            next_ref: third.to_owned(),
        })),
        "Fns" => Ok(Action::FinishNewService(FinishNewService {
            warning,
            time,
            next_ref: third.to_owned(),
        })),
        "Fjo" => Ok(Action::FinishJoin(FinishJoin {
            warning,
            time,
            other_ref: third.to_owned(),
        })),
        "Fer" => {
            let mut exits = Vec::new();
            for part in third.split(' ').filter(|s| !s.is_empty()) {
                exits.push(cell_from_id(part)?);
            }
            Ok(Action::FinishExit(FinishExit {
                warning,
                time,
                exits,
            }))
        }
        "Frh-sh" => Ok(Action::FinishShuttleRemainHere(FinishShuttleRemainHere {
            warning,
            time,
            other_ref: third.to_owned(),
        })),
        "Fns-sh" => Ok(Action::FinishShuttleNewService(FinishShuttleNewService {
            warning,
            time,
            other_ref: third.to_owned(),
            next_ref: fourth.to_owned(),
        })),
        _ => Err(format!("Unsupported timetable action \"{word}\"")),
    }
}

fn parse_action(field: &str, seen_location: bool) -> Result<Action, String> {
    let (warning, text) = match field.strip_prefix('W') {
        Some(rest) => (Some(true), rest),
        None => (None, field),
    };
    if text == "Frh" {
        return Ok(Action::FinishRemainHere(FinishRemainHere { warning }));
    }
    let Some(time) = time_of(text) else {
        return Err(format!("no time in \"{field}\""));
    };
    let rest = text.get(6..).unwrap_or("");
    let mut parts = rest.split(';');
    let word = parts.next().unwrap_or("");
    let third = parts.next();
    let fourth = parts.next();
    if time_of(rest).is_some() || !is_railos_command(word) {
        return parse_stop(time, rest, seen_location, warning);
    }
    parse_command(word, time, third, fourth, warning)
}

fn parse_service(entry: &str) -> Result<Service, String> {
    let cleaned = strip_spaces(entry);
    let mut fields = cleaned.split(',').filter(|f| !f.is_empty());
    let header = fields
        .next()
        .ok_or_else(|| "empty service entry".to_owned())?;
    let info: Vec<&str> = header.split(';').collect();
    let reference = info
        .first()
        .copied()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing service ref in \"{header}\""))?;
    let mut actions = Vec::new();
    let mut repeat = None;
    let mut seen = false;
    for field in fields {
        if let Some(rest) = field.strip_prefix("R;") {
            let mut parts = rest.split(';');
            let mins = parts.next();
            let digits = parts.next();
            let count = parts.next();
            repeat = Some(Repeat {
                interval_minutes: number_field(mins, "repeat interval")?,
                headcode_increment: whole_i64_field(digits, "repeat increment")?,
                count: whole_i64_field(count, "repeat count")?,
            });
            continue;
        }
        let action = parse_action(field, seen)?;
        if matches!(action, Action::Stop(_) | Action::Pass(_)) {
            seen = true;
        }
        actions.push(action);
    }
    let description = info
        .get(1)
        .copied()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let train = train_spec(&info)?;
    Ok(Service {
        reference: reference.to_owned(),
        description,
        train,
        actions,
        repeat,
    })
}

fn opening_time<'a>(entries: &[&'a str]) -> Option<(Vec<&'a str>, SimTime, Vec<&'a str>)> {
    for (index, &entry) in entries.iter().enumerate() {
        let Some(start_time) = time_of(&strip_spaces(entry)) else {
            continue;
        };
        let before = entries.get(..index).unwrap_or(&[]).to_vec();
        let rest = entries.get(index + 1..).unwrap_or(&[]).to_vec();
        return Some((before, start_time, rest));
    }
    None
}

fn is_blank(entry: &str) -> bool {
    entry.chars().all(|c| c == ',' || is_js_space(c))
}

/// why: RailOS stops at a blank entry.
fn split_at_end<'a>(raw: &'a [&'a str]) -> (&'a [&'a str], &'a [&'a str]) {
    match raw.iter().position(|entry| is_blank(entry)) {
        Some(end) => (raw.get(..end).unwrap_or(&[]), raw.get(end..).unwrap_or(&[])),
        None => (raw, &[]),
    }
}

/// Replaces every match of JavaScript regex `/\s*[\r\n]+\s*/g` with a single space.
fn collapse_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_ws = String::new();
    let mut saw_newline = false;
    for ch in text.chars() {
        if ch == '\r' || ch == '\n' {
            pending_ws.clear();
            saw_newline = true;
        } else if is_js_space(ch) {
            if !saw_newline {
                pending_ws.push(ch);
            }
        } else {
            if saw_newline {
                out.push(' ');
                saw_newline = false;
            } else {
                out.push_str(&pending_ws);
                pending_ws.clear();
            }
            out.push(ch);
        }
    }
    if saw_newline {
        out.push(' ');
    } else {
        out.push_str(&pending_ws);
    }
    out
}

/// why: RailOS passes over an entry that starts with a star, whatever is in it. The rest is kept as written, so it exports the same.
fn comment_text(entry: &str) -> Option<String> {
    let text = js::trim(entry);
    text.strip_prefix('*').map(collapse_newlines)
}

enum OwnedEntry {
    Service(Service),
    Comment(String),
}

fn read_entries(live: &[&str], warnings: &mut Vec<String>) -> Vec<OwnedEntry> {
    let mut entries = Vec::new();
    let mut seen_refs: IndexSet<ServiceRef> = IndexSet::new();
    let mut next_prefix: IndexMap<ServiceRef, usize> = IndexMap::new();
    for &raw in live {
        if let Some(text) = comment_text(raw) {
            entries.push(OwnedEntry::Comment(text));
            continue;
        }
        let entry = strip_spaces(raw);
        match parse_service(&entry) {
            Ok(mut service) => {
                let unique = unique_ref(&service.reference, &seen_refs, &mut next_prefix);
                if unique != service.reference {
                    warnings.push(format!(
                        "duplicate service ref \"{}\" renamed to \"{unique}\".",
                        service.reference
                    ));
                    service.reference = unique;
                }
                seen_refs.insert(service.reference.clone());
                entries.push(OwnedEntry::Service(service));
            }
            Err(message) => {
                let preview: String = entry.chars().take(40).collect();
                warnings.push(format!(
                    "timetable entry \"{preview}…\": {message}; skipped."
                ));
            }
        }
    }
    entries
}

/// why: the caller decodes Windows-1252 via `decode_railos_text`; a bad entry is skipped with a warning,
/// and a file with no start time returns `InvalidRailosFileError`.
pub fn convert_railos_timetable(
    text: &str,
    title: Option<&str>,
) -> Result<RailosTimetableResult, InvalidRailosFileError> {
    let mut warnings = Vec::new();
    let parts: Vec<&str> = text.split('\0').collect();
    let Some((before, start_time, rest)) = opening_time(&parts) else {
        return Err(InvalidRailosFileError(
            "Not a RailOS timetable: no start time found.".to_owned(),
        ));
    };
    let (live, after) = split_at_end(&rest);
    if !before.iter().all(|entry| is_blank(entry)) {
        warnings.push("Text before the start time was not imported; RailOS ignores it.".to_owned());
    }
    let owned_entries = read_entries(live, &mut warnings);
    if !after.iter().all(|entry| is_blank(entry)) {
        warnings.push(
            "Text after the end of the timetable was not imported; RailOS ignores it.".to_owned(),
        );
    }
    let base = Timetable {
        version: SERIALIZED_TIMETABLE_VERSION,
        title: title.filter(|t| !t.is_empty()).map(str::to_owned),
        start_time,
        services: Vec::new(),
        comments: Vec::new(),
    };
    let timetable = with_entries(
        &base,
        owned_entries.iter().map(|entry| match entry {
            OwnedEntry::Service(service) => TimetableEntry::Service(service),
            OwnedEntry::Comment(text) => TimetableEntry::Comment(text),
        }),
    );
    Ok(RailosTimetableResult {
        timetable,
        warnings,
    })
}
