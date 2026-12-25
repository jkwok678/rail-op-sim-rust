//! What a train does, in the words of RailOS's timetable lists.

use indexmap::IndexSet;

use super::locations::CellInfo;
use super::time::SimTime;
use super::types::{Action, Cell, Split};
use super::workings::{Place, Working, WorkingEvent, event_end_time};
use crate::js;

/// why: RailOS puts the other headcode after the words in its text list, but beside the time in its spreadsheet, so it is kept apart.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkingLine {
    pub time: SimTime,
    pub words: String,
    pub other_headcode: Option<String>,
    /// why: a spreadsheet names each row after the first run, so the last run of a shuttle has to say in its own column that it ends.
    pub ends_shuttle: bool,
}

/// why: written as the performance log writes it, so the two can be compared.
pub fn cell_text(cell: Cell) -> String {
    format!("({}, {})", cell.gx, cell.gy)
}

fn place_text(place: Option<Place<'_>>, lookup: &impl Fn(Cell) -> CellInfo) -> String {
    match place {
        None => "an unknown place".to_owned(),
        Some(Place::Name(name)) => name.to_owned(),
        Some(Place::Cell(cell)) => lookup(cell).name.unwrap_or_else(|| cell_text(cell)),
    }
}

fn created_words(rear: Cell, place: &str, lookup: &impl Fn(Cell) -> CellInfo) -> String {
    if lookup(rear).is_exit {
        format!("Enters at {}", place_text(Some(Place::Cell(rear)), lookup))
    } else {
        format!("Created at {place}")
    }
}

/// why: RailOS writes "front" for a rear split as well, which is its mistake.
fn split_words(end: &str, split: &Split, place: &str) -> String {
    let [mass, power] = [split.mass_percent, split.power_percent]
        .map(|percent| js::number_to_string(percent.unwrap_or(50.0)));
    format!("Splits from {end} [mass%-power% = {mass}-{power}] at {place} to form")
}

/// why: as RailOS, the exits are named together only when they share one name, and listed unless the only one is already given by its cell.
fn exit_words(exits: &[Cell], lookup: &impl Fn(Cell) -> CellInfo) -> String {
    let names: IndexSet<Option<String>> = exits.iter().map(|&exit| lookup(exit).name).collect();
    let name = names
        .first()
        .and_then(Option::as_deref)
        .filter(|name| !name.is_empty());
    let cells: Vec<String> = exits.iter().copied().map(cell_text).collect();
    let cells = cells.join(" ");
    if exits.len() == 1 && name.is_none() {
        return format!("Exits railway at {cells}");
    }
    let at = name
        .filter(|_| names.len() == 1)
        .map(|name| format!(" at {name}"))
        .unwrap_or_default();
    format!("Exits railway{at}, allowable exit element(s): {cells}")
}

/// The words for one action, or nothing for a stop, which can take two lines.
fn words_for(
    event: &WorkingEvent<'_>,
    run: i64,
    place: &str,
    lookup: &impl Fn(Cell) -> CellInfo,
) -> Option<String> {
    let new_service_from = || format!("New service at {place} from");
    let repeat_shuttle_from = || format!("Repeat shuttle service at {place} from");
    let forms_new_service = || format!("At {place} forms new service");
    Some(match event.action {
        Action::Stop(_) => return None,
        Action::StartNew(a) => created_words(a.rear, place, lookup),
        Action::StartFromSplit(_) => format!("New service at {place} split from"),
        Action::StartNewService(_) => new_service_from(),
        Action::StartNewShuttle(a) if run == 0 => created_words(a.rear, place, lookup),
        Action::StartNewShuttle(_) => repeat_shuttle_from(),
        Action::StartShuttle(_) if run == 0 => new_service_from(),
        Action::StartShuttle(_) => repeat_shuttle_from(),
        Action::StartFromShuttle(_) => new_service_from(),
        Action::Pass(_) => format!("Passes {place}"),
        Action::ChangeDirection(_) => format!("Changes direction at {place}"),
        Action::FrontSplit(split) => split_words("front", split, place),
        Action::RearSplit(split) => split_words("rear", split, place),
        Action::JoinedBy(_) => format!("Joined at {place} by"),
        Action::ChangeDescription(_) => format!("Changes description at {place}"),
        Action::ChangeMaxSpeed(a) => format!(
            "Change maximum speed to {} at {place}",
            js::number_to_string(a.max_speed_kmh)
        ),
        Action::FinishNewService(_) => forms_new_service(),
        Action::FinishJoin(_) => format!("At {place} joins"),
        Action::FinishToShuttle(_) => forms_new_service(),
        Action::FinishRemainHere(_) => format!("Terminates at {place}"),
        Action::FinishExit(a) => exit_words(&a.exits, lookup),
        Action::FinishShuttleRemainHere(_) if event.linked.is_some() => forms_new_service(),
        Action::FinishShuttleRemainHere(_) => format!("Terminates shuttle service at {place}"),
        Action::FinishShuttleNewService(_) => forms_new_service(),
    })
}

fn stop_lines(event: &WorkingEvent<'_>, place: &str) -> Vec<(String, Option<SimTime>)> {
    let arrive = event.stop_times.and_then(|times| times.arrive);
    let depart = event.stop_times.and_then(|times| times.depart);
    if arrive.is_some() && arrive == depart {
        return vec![(format!("Arrives & departs {place}"), arrive)];
    }
    vec![
        (format!("Arrives at {place}"), arrive),
        (format!("Departs from {place}"), depart),
    ]
}

fn event_lines(
    event: &WorkingEvent<'_>,
    previous: Option<&WorkingEvent<'_>>,
    run: i64,
    lookup: &impl Fn(Cell) -> CellInfo,
) -> Vec<WorkingLine> {
    let place = place_text(event.place, lookup);
    let timed = match words_for(event, run, &place, lookup) {
        None => stop_lines(event, &place),
        // why: a train that stays has no time of its own, so RailOS gives it the one before.
        Some(words) => vec![(words, event.time.or_else(|| event_end_time(previous?)))],
    };
    timed
        .into_iter()
        .filter_map(|(words, time)| {
            Some(WorkingLine {
                time: time?,
                words,
                other_headcode: event.linked.as_ref().map(|linked| linked.headcode.clone()),
                ends_shuttle: matches!(event.action, Action::FinishShuttleRemainHere(_))
                    && event.linked.is_none(),
            })
        })
        .collect()
}

/// why: every run of a service gives the same number of lines, in the same order, so a spreadsheet can set them side by side.
///
/// `lookup` describes a cell, as only the railway knows its name and which cells are exits.
pub fn working_lines(
    working: &Working<'_>,
    lookup: &impl Fn(Cell) -> CellInfo,
) -> Vec<WorkingLine> {
    let previous = std::iter::once(None).chain(working.events.iter().map(Some));
    working
        .events
        .iter()
        .zip(previous)
        .flat_map(|(event, previous)| event_lines(event, previous, working.run, lookup))
        .collect()
}
