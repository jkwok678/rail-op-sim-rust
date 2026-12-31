//! Writing a `Timetable` out as a RailOS `.ttb` text file.
//!
//! why: RailOS refuses a whole .ttb over one bad entry, so whatever it would refuse is changed or left out here, and always with a warning.

use indexmap::{IndexMap, IndexSet};

use super::characters::{known_characters, plain_text};
use super::timetable::RAILOS_COMMANDS;
use crate::numbers;
use crate::timetable::{
    Action, Cell, Repeat, Service, ServiceRef, SimTime, Split, Stop, Timetable, TimetableEntry,
    TrainSpec, action_time, creates_train, entries_of, format_sim_time, is_finish_action,
    is_lone_time, is_start_action, starts_standing,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailosTimetableText {
    pub text: String,
    pub warnings: Vec<String>,
}

const END_OF_TIME: f64 = 96.0 * 3600.0;
const MAX_ENTRY_LENGTH: usize = 9999;
const MAX_DESCRIPTION_LENGTH: usize = 60;

#[derive(Debug, Clone, Copy)]
struct Limits {
    least: f64,
    most: f64,
}

const SPEED: Limits = Limits {
    least: 10.0,
    most: 400.0,
};
const START_SPEED: Limits = Limits {
    least: 0.0,
    most: 400.0,
};
const MASS: Limits = Limits {
    least: 1.0,
    most: 10_000.0,
};
const POWER: Limits = Limits {
    least: 0.0,
    most: 100_000.0,
};
const MASS_SHARE: Limits = Limits {
    least: 1.0,
    most: 99.0,
};
const POWER_SHARE: Limits = Limits {
    least: 0.0,
    most: 100.0,
};
const DWELL: Limits = Limits {
    least: 30.0,
    most: END_OF_TIME,
};
const REPEAT_MINUTES: Limits = Limits {
    least: 1.0,
    most: 999.0,
};
const REPEAT_INCREMENT: Limits = Limits {
    least: 0.0,
    most: 99.0,
};
const REPEAT_COUNT: Limits = Limits {
    least: 1.0,
    most: 9999.0,
};

/// why: returned for a part no .ttb can hold; the caller decides how much has to go with it.
struct Unwritable(String);

fn unwritable(message: impl Into<String>) -> Unwritable {
    Unwritable(message.into())
}

/// why: the inverse of the importer's `railos_cell`; RailOS counts rows upwards and writes a negative as N.
fn element_id(cell: Cell) -> String {
    let axis = |value: i32| {
        let sign = if value < 0 { "N" } else { "" };
        format!("{sign}{}", value.unsigned_abs())
    };
    format!("{}-{}", axis(cell.gx), axis(cell.gy.wrapping_neg()))
}

fn cell_pair(rear: Cell, front: Cell) -> String {
    format!("{} {}", element_id(rear), element_id(front))
}

/// why: the last four characters are the headcode, and a leading star would turn the service into a comment.
fn is_railos_ref(reference: &str) -> bool {
    let len = reference.chars().count();
    if !(4..=8).contains(&len) {
        return false;
    }
    if reference.starts_with([' ', '*']) || reference.contains([',', ';']) {
        return false;
    }
    if !reference.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return false;
    }
    let tail_start = reference.len().saturating_sub(4);
    reference
        .get(tail_start..)
        .is_some_and(|tail| tail.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn whole_minute(time: SimTime) -> SimTime {
    (time / 60.0).floor() * 60.0
}

fn fmt_num(value: f64) -> String {
    numbers::to_text(value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoneRead {
    Arrival,
    Departure,
}

impl LoneRead {
    fn as_str(self) -> &'static str {
        match self {
            Self::Arrival => "arrival",
            Self::Departure => "departure",
        }
    }
}

struct ServiceWriter {
    links: IndexSet<ServiceRef>,
    notes: Vec<String>,
    seen_location: bool,
    times_with_seconds: usize,
    /// why: `standing` is whether the train is at a stop, which is all RailOS has to tell a lone departure from an arrival.
    standing: bool,
}

impl ServiceWriter {
    fn new(standing: bool) -> Self {
        Self {
            links: IndexSet::new(),
            notes: Vec::new(),
            seen_location: false,
            times_with_seconds: 0,
            standing,
        }
    }

    fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }

    fn all_notes(&self) -> Vec<String> {
        let count = self.times_with_seconds;
        if count == 0 {
            return self.notes.clone();
        }
        let mut notes = self.notes.clone();
        let label = if count == 1 {
            "1 time".to_owned()
        } else {
            format!("{count} times")
        };
        notes.push(format!(
            "{label} lost the seconds; RailOS uses whole minutes."
        ));
        notes
    }

    fn clock(&mut self, time: SimTime) -> Result<String, Unwritable> {
        if !(0.0..END_OF_TIME).contains(&time) {
            return Err(unwritable("a time is outside 00:00 to 95:59"));
        }
        if time % 60.0 != 0.0 {
            self.times_with_seconds += 1;
        }
        Ok(format_sim_time(whole_minute(time), false))
    }

    fn number(&mut self, value: f64, limits: Limits, what: &str) -> Result<String, Unwritable> {
        if !value.is_finite() {
            return Err(unwritable(format!("the {what} is not a number")));
        }
        let fitted = numbers::min(limits.most, numbers::max(limits.least, value));
        if fitted != value {
            self.note(format!(
                "the {what} {} was written as {}, the nearest RailOS allows.",
                fmt_num(value),
                fmt_num(fitted)
            ));
        }
        Ok(fmt_num(fitted))
    }

    fn whole(&mut self, value: f64, limits: Limits, what: &str) -> Result<String, Unwritable> {
        let rounded = value.round();
        if value.is_finite() && rounded != value {
            self.note(format!(
                "the {what} {} was rounded; RailOS uses whole numbers.",
                fmt_num(value)
            ));
        }
        self.number(rounded, limits, what)
    }

    fn service_ref(&mut self, reference: &str) -> Result<String, Unwritable> {
        if !is_railos_ref(reference) {
            return Err(unwritable(format!(
                "RailOS cannot use \"{reference}\" as a service reference, which must be 4 to 8 characters and end in four letters or digits"
            )));
        }
        self.links.insert(reference.to_owned());
        Ok(reference.to_owned())
    }

    fn text(
        &mut self,
        text: &str,
        what: &str,
        max_length: Option<usize>,
    ) -> Result<String, Unwritable> {
        let plain = plain_text(text);
        let sliced = match max_length {
            Some(max) => plain.chars().take(max).collect::<String>(),
            None => plain,
        };
        let written = sliced.trim().to_owned();
        if written.is_empty() {
            return Err(unwritable(format!("the {what} is empty")));
        }
        if written != text {
            self.note(format!(
                "the {what} \"{text}\" was written as \"{written}\"."
            ));
        }
        Ok(written)
    }

    fn location(&mut self, name: &str) -> Result<String, Unwritable> {
        let written = self.text(name, "location", None)?;
        let starts_with_time = {
            let b = written.as_bytes();
            matches!(b, [h0, h1, b':', ..] if h0.is_ascii_digit() && h1.is_ascii_digit())
        };
        if RAILOS_COMMANDS.contains(&written.as_str()) || starts_with_time {
            return Err(unwritable(format!(
                "RailOS would not read \"{written}\" as a location"
            )));
        }
        Ok(written)
    }

    /// why: a lone time has no label in the file, so RailOS takes each in turn as leaving the last stop or reaching the next.
    fn lone_time_read(&self) -> LoneRead {
        if self.standing {
            LoneRead::Departure
        } else {
            LoneRead::Arrival
        }
    }

    fn stop_times(&mut self, stop: &Stop) -> Result<Vec<String>, Unwritable> {
        if let (Some(arrive), Some(depart)) = (stop.arrive, stop.depart) {
            return Ok(vec![self.clock(arrive)?, self.clock(depart)?]);
        }
        let Some(time) = stop.arrive.or(stop.depart) else {
            return Err(unwritable("it has no time"));
        };
        let booked = if stop.arrive.is_none() {
            LoneRead::Departure
        } else {
            LoneRead::Arrival
        };
        // why: our own timetables use the same label for every lone time after the first location, so only an unusual one is worth a word.
        let usual = if self.seen_location {
            LoneRead::Arrival
        } else {
            LoneRead::Departure
        };
        let read = self.lone_time_read();
        let written = self.clock(time)?;
        if booked != usual && booked != read {
            self.note(format!(
                "the only time at \"{}\" is {written}, booked as its {}, but RailOS will read it as its {}.",
                stop.location,
                booked.as_str(),
                read.as_str()
            ));
        }
        Ok(vec![written])
    }

    /// why: RailOS refuses the file for a longer dwell than its default on a departure.
    fn dwell(&mut self, stop: &Stop, is_lone: bool) -> Result<Vec<String>, Unwritable> {
        let Some(seconds) = stop.min_dwell_seconds else {
            return Ok(Vec::new());
        };
        let leaving = is_lone && self.lone_time_read() == LoneRead::Departure;
        if leaving && seconds > DWELL.least {
            self.note(format!(
                "the minimum dwell {} at \"{}\" was left out; RailOS only allows one on an arrival.",
                fmt_num(seconds),
                stop.location
            ));
            return Ok(Vec::new());
        }
        Ok(vec![self.whole(seconds, DWELL, "minimum dwell")?])
    }

    /// why: RailOS refuses the file for a warning on either of these.
    fn warning_prefix(&mut self, action: &Action) -> &'static str {
        if !action.warning() {
            return "";
        }
        if !matches!(action, Action::FinishRemainHere(_) | Action::FinishJoin(_)) {
            return "W";
        }
        self.note("the warning on its finish was left out; RailOS allows none.");
        ""
    }

    fn split_fields(&mut self, split: &Split) -> Result<Vec<String>, Unwritable> {
        let reference = self.service_ref(&split.new_ref)?;
        if split.mass_percent.is_none() && split.power_percent.is_none() {
            return Ok(vec![reference]);
        }
        let mass = self.whole(split.mass_percent.unwrap_or(50.0), MASS_SHARE, "mass share")?;
        let power = self.whole(
            split.power_percent.unwrap_or(50.0),
            POWER_SHARE,
            "power share",
        )?;
        Ok(vec![reference, format!("{mass}-{power}")])
    }

    fn exit_ids(&mut self, exits: &[Cell]) -> Result<String, Unwritable> {
        let ids: IndexSet<String> = exits.iter().copied().map(element_id).collect();
        if ids.is_empty() {
            return Err(unwritable("it names no exit"));
        }
        if ids.len() < exits.len() {
            self.note("an exit listed twice was written once.");
        }
        Ok(ids.into_iter().collect::<Vec<_>>().join(" "))
    }

    fn action(&mut self, action: &Action) -> Result<String, Unwritable> {
        let mut fields = Vec::new();
        if let Some(time) = action_time_field(action) {
            fields.push(self.clock(time)?);
        }
        match action {
            Action::StartNew(a) => {
                fields.push("Snt".to_owned());
                fields.push(cell_pair(a.rear, a.front));
                if a.signaller_control == Some(true) {
                    fields.push("S".to_owned());
                }
            }
            Action::StartNewShuttle(a) => {
                fields.push("Snt-sh".to_owned());
                fields.push(cell_pair(a.rear, a.front));
                fields.push(self.service_ref(&a.other_ref)?);
            }
            Action::StartFromSplit(a) => {
                fields.push("Sfs".to_owned());
                fields.push(self.service_ref(&a.from_ref)?);
            }
            Action::StartNewService(a) => {
                fields.push("Sns".to_owned());
                fields.push(self.service_ref(&a.from_ref)?);
            }
            Action::StartShuttle(a) => {
                fields.push("Sns-sh".to_owned());
                fields.push(self.service_ref(&a.other_ref)?);
                fields.push(self.service_ref(&a.from_ref)?);
            }
            Action::StartFromShuttle(a) => {
                fields.push("Sns-fsh".to_owned());
                fields.push(self.service_ref(&a.from_ref)?);
            }
            Action::Stop(stop) => {
                let location = self.location(&stop.location)?;
                fields.extend(self.stop_times(stop)?);
                fields.push(location);
                fields.extend(self.dwell(stop, is_lone_time(action))?);
            }
            Action::Pass(a) => {
                fields.push("pas".to_owned());
                fields.push(self.location(&a.location)?);
            }
            Action::ChangeDirection(_) => fields.push("cdt".to_owned()),
            Action::FrontSplit(a) => {
                fields.push("fsp".to_owned());
                fields.extend(self.split_fields(a)?);
            }
            Action::RearSplit(a) => {
                fields.push("rsp".to_owned());
                fields.extend(self.split_fields(a)?);
            }
            Action::JoinedBy(a) => {
                fields.push("jbo".to_owned());
                fields.push(self.service_ref(&a.other_ref)?);
            }
            Action::ChangeDescription(a) => {
                fields.push("dsc".to_owned());
                fields.push(self.text(
                    &a.description,
                    "new description",
                    Some(MAX_DESCRIPTION_LENGTH),
                )?);
            }
            Action::ChangeMaxSpeed(a) => {
                fields.push("cms".to_owned());
                fields.push(self.whole(a.max_speed_kmh, SPEED, "new maximum speed")?);
            }
            Action::FinishNewService(a) => {
                fields.push("Fns".to_owned());
                fields.push(self.service_ref(&a.next_ref)?);
            }
            Action::FinishJoin(a) => {
                fields.push("Fjo".to_owned());
                fields.push(self.service_ref(&a.other_ref)?);
            }
            Action::FinishToShuttle(a) => {
                fields.push("F-nshs".to_owned());
                fields.push(self.service_ref(&a.next_ref)?);
            }
            Action::FinishRemainHere(_) => fields.push("Frh".to_owned()),
            Action::FinishExit(a) => {
                fields.push("Fer".to_owned());
                fields.push(self.exit_ids(&a.exits)?);
            }
            Action::FinishShuttleRemainHere(a) => {
                fields.push("Frh-sh".to_owned());
                fields.push(self.service_ref(&a.other_ref)?);
            }
            Action::FinishShuttleNewService(a) => {
                fields.push("Fns-sh".to_owned());
                fields.push(self.service_ref(&a.other_ref)?);
                fields.push(self.service_ref(&a.next_ref)?);
            }
        }
        if matches!(action, Action::Stop(_) | Action::Pass(_)) {
            self.seen_location = true;
            self.standing = is_lone_time(action) && !self.standing;
        }
        let prefix = self.warning_prefix(action);
        Ok(format!("{prefix}{}", fields.join(";")))
    }
}

/// The `time` field on actions that carry one (excludes `Stop` and `FinishRemainHere`).
fn action_time_field(action: &Action) -> Option<SimTime> {
    if matches!(action, Action::Stop(_) | Action::FinishRemainHere(_)) {
        None
    } else {
        action_time(action)
    }
}

fn starts_under_signaller(action: &Action) -> bool {
    matches!(action, Action::StartNew(a) if a.signaller_control == Some(true))
}

/// why: RailOS refuses a file with a half-written service in it.
fn assert_complete(service: &Service) -> Result<(), Unwritable> {
    let Some((first, rest)) = service.actions.split_first() else {
        return Err(unwritable("it does not begin with a start"));
    };
    if !is_start_action(first) {
        return Err(unwritable("it does not begin with a start"));
    }
    if creates_train(first) && service.train.is_none() {
        return Err(unwritable("it starts a new train but has no train type"));
    }
    if starts_under_signaller(first) {
        return Ok(());
    }
    let Some((last, middle)) = rest.split_last() else {
        return Err(unwritable("it does not end with a finish"));
    };
    if !is_finish_action(last) {
        return Err(unwritable("it does not end with a finish"));
    }
    if middle
        .iter()
        .any(|a| is_start_action(a) || is_finish_action(a))
    {
        return Err(unwritable("it starts or finishes more than once"));
    }
    Ok(())
}

fn train_figures(spec: TrainSpec, w: &mut ServiceWriter) -> Result<Vec<String>, Unwritable> {
    let mass_str = w.whole(spec.mass_tonnes, MASS, "mass")?;
    let mass_val = mass_str.parse::<f64>().unwrap_or(spec.mass_tonnes);
    let brake_limits = Limits {
        least: mass_val / 100.0,
        most: mass_val,
    };
    let mut out = vec![
        w.whole(spec.start_speed_kmh, START_SPEED, "starting speed")?,
        w.whole(spec.max_speed_kmh, SPEED, "maximum speed")?,
        mass_str,
        w.number(spec.brake_force_tonnes, brake_limits, "brake force")?,
        w.whole(spec.power_kw, POWER, "power")?,
    ];
    if let Some(signaller_speed) = spec.signaller_speed_kmh {
        out.push(w.whole(signaller_speed, SPEED, "signaller speed")?);
    }
    Ok(out)
}

fn write_description(
    service: &Service,
    needed: bool,
    w: &mut ServiceWriter,
) -> Result<Vec<String>, Unwritable> {
    if let Some(description) = service.description.as_deref()
        && !description.is_empty()
        && !plain_text(description).is_empty()
    {
        return Ok(vec![w.text(
            description,
            "description",
            Some(MAX_DESCRIPTION_LENGTH),
        )?]);
    }
    if service
        .description
        .as_deref()
        .is_some_and(|d| !d.is_empty())
    {
        w.note("the description could not be written.");
    }
    if !needed {
        return Ok(Vec::new());
    }
    w.note("RailOS needs a description, so the service reference was used.");
    Ok(vec![service.reference.clone()])
}

fn write_header(service: &Service, w: &mut ServiceWriter) -> Result<String, Unwritable> {
    let starts_train = service.actions.first().is_some_and(creates_train);
    if service.train.is_some() && !starts_train {
        w.note("the train type was left out; RailOS only allows one on a new train.");
    }
    let mut parts = vec![w.service_ref(&service.reference)?];
    parts.extend(write_description(service, starts_train, w)?);
    if let Some(train) = service.train
        && starts_train
    {
        parts.extend(train_figures(train, w)?);
    }
    Ok(parts.join(";"))
}

fn write_actions(actions: &[Action], w: &mut ServiceWriter) -> Result<Vec<String>, Unwritable> {
    if let Some(first) = actions.first()
        && starts_under_signaller(first)
    {
        if actions.len() > 1 {
            w.note("everything after its start was left out; RailOS gives a train that starts under signaller control no timetable.");
        }
        // why: with nothing after it, RailOS looks for the start at a fixed place in the line, and the W moves it.
        if first.warning() {
            w.note("the warning on its start was left out.");
        }
        let mut clean = first.clone();
        clean.set_warning(None);
        return Ok(vec![w.action(&clean)?]);
    }
    let mut written = Vec::new();
    for (index, action) in actions.iter().enumerate() {
        match w.action(action) {
            Ok(field) => written.push(field),
            Err(err) => {
                let optional = !is_start_action(action) && !is_finish_action(action);
                if !optional {
                    return Err(err);
                }
                w.note(format!(
                    "action {} ({}) was left out: {}.",
                    index + 1,
                    action.kind(),
                    err.0
                ));
            }
        }
    }
    Ok(written)
}

fn is_whole_within(value: f64, limits: Limits) -> bool {
    value.is_finite() && value.fract() == 0.0 && value >= limits.least && value <= limits.most
}

fn last_time_of(action: &Action) -> SimTime {
    let base = action_time(action).unwrap_or(0.0);
    let depart = match action {
        Action::Stop(stop) => stop.depart.unwrap_or(0.0),
        _ => 0.0,
    };
    numbers::max(base, depart)
}

fn fits_railos(repeat: Repeat, service: &Service) -> bool {
    let last_time = service
        .actions
        .iter()
        .map(last_time_of)
        .fold(f64::NEG_INFINITY, numbers::max);
    let tail_digits = {
        let start = service.reference.len().saturating_sub(2);
        service
            .reference
            .get(start..)
            .is_some_and(|tail| tail.len() == 2 && tail.bytes().all(|b| b.is_ascii_digit()))
    };
    let inc = repeat.headcode_increment as f64;
    let count = repeat.count as f64;
    is_whole_within(repeat.interval_minutes, REPEAT_MINUTES)
        && is_whole_within(inc, REPEAT_INCREMENT)
        && is_whole_within(count, REPEAT_COUNT)
        && (repeat.headcode_increment == 0 || tail_digits)
        && last_time + repeat.interval_minutes * count * 60.0 < END_OF_TIME
}

/// why: a nearby interval or count would run different trains, so a repeat is written exactly or not at all.
fn write_repeat(service: &Service, w: &mut ServiceWriter) -> Vec<String> {
    let Some(repeat) = service.repeat else {
        return Vec::new();
    };
    if fits_railos(repeat, service) {
        return vec![format!(
            "R;{};{};{}",
            fmt_num(repeat.interval_minutes),
            repeat.headcode_increment,
            repeat.count
        )];
    }
    w.note(format!(
        "its repeats were left out (every {} minutes, headcode up by {}, {} times); RailOS does not allow those figures.",
        fmt_num(repeat.interval_minutes),
        repeat.headcode_increment,
        repeat.count
    ));
    Vec::new()
}

fn write_service(service: &Service, w: &mut ServiceWriter) -> Result<String, Unwritable> {
    assert_complete(service)?;
    let mut parts = vec![write_header(service, w)?];
    parts.extend(write_actions(&service.actions, w)?);
    parts.extend(write_repeat(service, w));
    let entry = parts.join(",");
    if entry.chars().count() > MAX_ENTRY_LENGTH {
        return Err(unwritable("it is too long for RailOS"));
    }
    Ok(entry)
}

fn write_start_time(start_time: SimTime, warnings: &mut Vec<String>) -> String {
    let safe_start = if start_time.is_nan() || start_time == 0.0 {
        0.0
    } else {
        start_time
    };
    let fitted = whole_minute(numbers::min(
        END_OF_TIME - 60.0,
        numbers::max(0.0, safe_start),
    ));
    let clock = format_sim_time(fitted, false);
    if fitted != start_time {
        warnings.push(format!(
            "The timetable's start time was written as {clock}; RailOS uses whole minutes from 00:00 to 95:59."
        ));
    }
    // why: RailOS ignores the rest of this entry, and its own files end the line here.
    format!("{clock}\r\n")
}

fn write_comment(text: &str, warnings: &mut Vec<String>) -> String {
    let known = known_characters(text);
    let written: String = known.chars().take(MAX_ENTRY_LENGTH - 1).collect();
    if known != text {
        warnings.push(format!(
            "The comment \"{text}\" was written as \"{written}\"."
        ));
    } else if written != known {
        let preview: String = text.chars().take(40).collect();
        warnings.push(format!(
            "The comment \"{preview}…\" was cut short; it is too long for RailOS."
        ));
    }
    format!("*{written}")
}

/// why: one service left out takes the other end of its links with it, and RailOS checks both ends.
fn broken_links(
    written: &IndexMap<ServiceRef, ServiceWriter>,
    omitted: &IndexSet<ServiceRef>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for (reference, writer) in written {
        for link in &writer.links {
            if omitted.contains(link) && !written.contains_key(link) {
                warnings.push(format!(
                    "Service \"{reference}\" refers to \"{link}\", which was left out, so RailOS will refuse the file until that is corrected."
                ));
            }
        }
    }
    warnings
}

/// why: the title is not in the text, because RailOS names a timetable after its file; encode the text with `encode_railos_text`.
pub fn write_railos_timetable(timetable: &Timetable) -> RailosTimetableText {
    let mut warnings = Vec::new();
    let mut entries = vec![write_start_time(timetable.start_time, &mut warnings)];
    let mut written: IndexMap<ServiceRef, ServiceWriter> = IndexMap::new();
    let mut omitted: IndexSet<ServiceRef> = IndexSet::new();

    for placed in entries_of(timetable) {
        match placed.entry {
            TimetableEntry::Comment(text) => entries.push(write_comment(text, &mut warnings)),
            TimetableEntry::Service(service) => {
                let name = format!("Service \"{}\"", service.reference);
                let mut w = ServiceWriter::new(starts_standing(service));
                match write_service(service, &mut w) {
                    Ok(entry) => {
                        entries.push(entry);
                        warnings.extend(
                            w.all_notes()
                                .into_iter()
                                .map(|note| format!("{name}: {note}")),
                        );
                        if written.contains_key(&service.reference) {
                            warnings.push(format!(
                                "{name}: another service has the same reference, so links to it are unclear."
                            ));
                        }
                        written.insert(service.reference.clone(), w);
                    }
                    Err(err) => {
                        omitted.insert(service.reference.clone());
                        warnings.push(format!("{name} was left out: {}.", err.0));
                    }
                }
            }
        }
    }

    warnings.extend(broken_links(&written, &omitted));
    if written.is_empty() {
        warnings
            .push("The file has no services, and RailOS needs at least one to open it.".to_owned());
    }
    let mut text = String::new();
    for entry in entries {
        text.push_str(&entry);
        text.push('\0');
    }
    RailosTimetableText { text, warnings }
}
