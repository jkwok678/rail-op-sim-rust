//! The results, one row at a time, so that only the rows in view are built.

use gpui_kit::{
    component::{ActiveTheme as _, button::Button, button::ButtonVariants as _},
    prelude::*,
    *,
};
use rail_core::timetable::{
    ClashCheck, ClashRow, DirectionCheck, DirectionFinding, OccupancyRow, TimetableAnalysis,
    format_sim_time,
};

use super::AnalysisPanel;

#[derive(Clone, Copy)]
pub(super) enum Check {
    Arrivals,
    Departures,
}

impl Check {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Arrivals => "Arrivals close together",
            Self::Departures => "Departures close together",
        }
    }

    fn section(self) -> Section {
        match self {
            Self::Arrivals => Section::Arrivals,
            Self::Departures => Section::Departures,
        }
    }

    /// The id of a part of this check's section.
    pub(super) fn id(self, part: &str) -> SharedString {
        format!("analysis-{}-{part}", self.section().key()).into()
    }
}

#[derive(Clone, Copy)]
pub(super) enum Section {
    Occupancy,
    Arrivals,
    Departures,
    Directions,
}

impl Section {
    fn key(self) -> &'static str {
        match self {
            Self::Occupancy => "occupancy",
            Self::Arrivals => "arrivals",
            Self::Departures => "departures",
            Self::Directions => "directions",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Occupancy => "Trains at one place together",
            Self::Arrivals => Check::Arrivals.title(),
            Self::Departures => Check::Departures.title(),
            Self::Directions => "Directions",
        }
    }

    fn note(self) -> &'static str {
        match self {
            Self::Occupancy => "* more trains than platforms",
            Self::Arrivals => {
                "Trains with the same letter share an earlier place. * one letter has as many trains as there are platforms"
            }
            Self::Departures => {
                "Trains with the same letter share a later place. * one letter has as many trains as there are platforms"
            }
            Self::Directions => "Worth checking, but there may be a good reason for each",
        }
    }
}

/// One row of the list. `shown` is its place in its section and `at` its place in the analysis.
#[derive(Clone, Copy)]
pub(super) enum Row {
    Title(Section),
    Minutes(Check),
    Note(Section, bool),
    Occupancy {
        shown: usize,
        at: usize,
    },
    Clash {
        check: Check,
        shown: usize,
        at: usize,
    },
    Direction(usize),
}

/// The places of `rows`, those starred first.
/// why: the sort keeps the order of place and time within each half.
fn starred_first<T>(rows: &[T], starred: impl Fn(&T) -> bool) -> Vec<usize> {
    let mut order: Vec<(bool, usize)> = rows.iter().map(|row| !starred(row)).zip(0..).collect();
    order.sort_by_key(|&(plain, _)| plain);
    order.into_iter().map(|(_, at)| at).collect()
}

pub(super) fn rows_of(analysis: &TimetableAnalysis) -> Vec<Row> {
    let mut rows = Vec::new();
    let heading = |rows: &mut Vec<Row>, section, empty| {
        rows.push(Row::Title(section));
        match section {
            Section::Arrivals => rows.push(Row::Minutes(Check::Arrivals)),
            Section::Departures => rows.push(Row::Minutes(Check::Departures)),
            Section::Occupancy | Section::Directions => {}
        }
        rows.push(Row::Note(section, empty));
    };
    heading(&mut rows, Section::Occupancy, analysis.occupancy.is_empty());
    let occupancy = starred_first(&analysis.occupancy, |row| row.overfull);
    rows.extend(
        (0..)
            .zip(occupancy)
            .map(|(shown, at)| Row::Occupancy { shown, at }),
    );
    for (check, found) in [
        (Check::Arrivals, &analysis.arrivals),
        (Check::Departures, &analysis.departures),
    ] {
        heading(&mut rows, check.section(), found.rows.is_empty());
        let order = starred_first(&found.rows, |row| row.full);
        rows.extend(
            (0..)
                .zip(order)
                .map(|(shown, at)| Row::Clash { check, shown, at }),
        );
    }
    heading(
        &mut rows,
        Section::Directions,
        analysis.directions.is_empty(),
    );
    rows.extend((0..analysis.directions.len()).map(Row::Direction));
    rows
}

fn platform_words(platforms: usize) -> String {
    let s = if platforms == 1 { "" } else { "s" };
    format!(", {platforms} platform{s}")
}

fn hint(check: DirectionCheck) -> &'static str {
    match check {
        DirectionCheck::StartsFacingBuffers => "may start facing buffers",
        DirectionCheck::ChangeMayBeMissing => "change of direction may be missing",
        DirectionCheck::ChangeMayBeUnneeded => "change of direction may not be needed",
    }
}

/// A place where trains are together, as a row heads it.
struct Heading<'a> {
    id: String,
    location: &'a str,
    starred: bool,
    time: Option<String>,
    trains: usize,
    platforms: usize,
}

/// A run of one service, as a row names it.
struct Train {
    reference: String,
    run: i64,
    remains_here: bool,
    /// When it moves and its letter, for trains close together.
    moves: Option<String>,
}

impl AnalysisPanel {
    pub(super) fn row(&self, at: usize, cx: &App) -> AnyElement {
        let Some(run) = &self.analysed else {
            return Empty.into_any_element();
        };
        let analysis = &run.analysis;
        let row = run.rows.get(at).copied();
        match row {
            Some(Row::Title(section)) => text_row(
                format!("analysis-{}", section.key()),
                section.title().into(),
            )
            .pt_1()
            .font_weight(FontWeight::MEDIUM)
            .test_support()
            .into_any_element(),
            Some(Row::Note(section, empty)) => text_row(
                format!("analysis-note-{}", section.key()),
                if empty {
                    "Nothing to report".into()
                } else {
                    section.note().into()
                },
            )
            .text_color(cx.theme().muted_foreground)
            .test_support()
            .into_any_element(),
            Some(Row::Minutes(check)) => match check {
                Check::Arrivals => self.arrivals.render(check, cx),
                Check::Departures => self.departures.render(check, cx),
            },
            Some(Row::Occupancy { shown, at }) => analysis
                .occupancy
                .get(at)
                .map(|row| self.occupancy(shown, row, cx))
                .unwrap_or_else(|| Empty.into_any_element()),
            Some(Row::Clash { check, shown, at }) => {
                let found: &ClashCheck = match check {
                    Check::Arrivals => &analysis.arrivals,
                    Check::Departures => &analysis.departures,
                };
                found
                    .rows
                    .get(at)
                    .map(|row| self.clash(check, shown, row, cx))
                    .unwrap_or_else(|| Empty.into_any_element())
            }
            Some(Row::Direction(at)) => analysis
                .directions
                .get(at)
                .map(|finding| self.direction(at, finding, cx))
                .unwrap_or_else(|| Empty.into_any_element()),
            None => Empty.into_any_element(),
        }
    }

    fn occupancy(&self, shown: usize, row: &OccupancyRow, cx: &App) -> AnyElement {
        let from = format_sim_time(row.from, false);
        let time = if row.from == row.to {
            from
        } else {
            format!("{from} to {}", format_sim_time(row.to, false))
        };
        let trains = row.trains.iter().map(|train| Train {
            reference: train.reference.clone(),
            run: train.run,
            remains_here: train.remains_here,
            moves: None,
        });
        let heading = Heading {
            id: format!("occupancy-{shown}"),
            location: &row.location,
            starred: row.overfull,
            time: Some(time),
            trains: row.trains.len(),
            platforms: row.platforms,
        };
        self.item(heading, trains, cx)
    }

    fn clash(&self, check: Check, shown: usize, row: &ClashRow, cx: &App) -> AnyElement {
        let trains = row.trains.iter().map(|train| Train {
            reference: train.reference.clone(),
            run: train.run,
            remains_here: false,
            moves: Some(format!(
                "{} {}",
                format_sim_time(train.time, false),
                train.letter
            )),
        });
        let heading = Heading {
            id: format!("{}-{shown}", check.section().key()),
            location: &row.location,
            starred: row.full,
            time: None,
            trains: row.trains.len(),
            platforms: row.platforms,
        };
        self.item(heading, trains, cx)
    }

    /// A place, and under it the trains there, each of which opens its service.
    fn item(
        &self,
        heading: Heading<'_>,
        trains: impl Iterator<Item = Train>,
        cx: &App,
    ) -> AnyElement {
        let Heading {
            id,
            location,
            starred,
            time,
            trains: count,
            platforms,
        } = heading;
        let count = format!("{count} trains{}", platform_words(platforms));
        let place = if starred {
            format!("* {location}")
        } else {
            location.to_owned()
        };
        let said = [Some(place.as_str()), time.as_deref(), Some(&count)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let headline = div()
            .flex()
            .gap_1p5()
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(starred, |this| this.text_color(cx.theme().danger))
                    .child(place),
            )
            .children(time.map(|time| div().flex_none().child(time)))
            .child(
                div()
                    .flex_none()
                    .text_color(cx.theme().muted_foreground)
                    .child(count),
            );
        let trains = (0..).zip(trains).map(|(at, train)| {
            let mut name = train.reference.clone();
            if train.run > 0 {
                name += &format!(" (repeat {})", train.run);
            }
            if train.remains_here {
                name += " remains here";
            }
            let button_id = format!("{id}-train-{at}");
            let moves = train.moves.map(|moves| {
                div()
                    .id(SharedString::from(format!("{button_id}-time")))
                    .aria_label(moves.clone())
                    .child(moves)
                    .test_support()
            });
            div()
                .flex()
                .gap_1()
                .child(self.opens(
                    button_id,
                    name,
                    format!("Open {}", train.reference),
                    train.reference,
                    None,
                ))
                .children(moves)
        });
        div()
            .id(SharedString::from(id.clone()))
            .aria_label(said)
            .w_full()
            .min_w_0()
            .px_2()
            .py_0p5()
            .child(headline)
            .child(div().flex().flex_wrap().gap_x_2().children(trains))
            .test_support()
            .into_any_element()
    }

    fn direction(&self, at: usize, finding: &DirectionFinding, cx: &App) -> AnyElement {
        let id = format!("directions-{at}");
        let name = match &finding.location {
            Some(location) => format!("{} at {location}", finding.reference),
            None => finding.reference.clone(),
        };
        let hint = hint(finding.check);
        div()
            .id(SharedString::from(id.clone()))
            .aria_label(format!("{name} {hint}"))
            .w_full()
            .min_w_0()
            .flex()
            .gap_1p5()
            .px_2()
            .py_0p5()
            .child(
                self.opens(
                    format!("{id}-open"),
                    name,
                    format!("Open this action in {}", finding.reference),
                    finding.reference.clone(),
                    Some(finding.action_index),
                )
                .flex_shrink_1()
                .min_w_0(),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(cx.theme().muted_foreground)
                    .child(hint),
            )
            .test_support()
            .into_any_element()
    }

    /// Underlined words that select a service.
    fn opens(
        &self,
        id: String,
        words: String,
        title: String,
        reference: String,
        action: Option<usize>,
    ) -> Button {
        let timetable = self.timetable.clone();
        Button::new(SharedString::from(id))
            .text()
            .accessibility_label(words.clone())
            .tooltip(title)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(10.))
                    .underline()
                    .child(words),
            )
            .on_click(move |_, _, cx| {
                timetable.update(cx, |timetable, cx| {
                    timetable.select_service(Some(&reference), action);
                    cx.notify();
                });
            })
    }
}

/// A line of words in the list.
fn text_row(id: String, text: SharedString) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .aria_label(text.clone())
        .w_full()
        .min_w_0()
        .px_2()
        .child(text)
}
