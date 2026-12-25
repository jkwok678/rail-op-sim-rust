//! Checking a timetable file, listing what is wrong with it.

use serde_json::{Map, Value};

use super::serialization::SERIALIZED_TIMETABLE_VERSION;
use super::time::try_parse_sim_time;
use super::types::{ActionKind, Timetable, TimetableComment};
use crate::js;

/// why: its own type so callers can tell a bad timetable file from a bug.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidTimetableError(pub String);

/// why: a broken file can have hundreds of bad actions; the first few say enough.
const MAX_LISTED_ISSUES: usize = 3;

/// What a value in the file has to be.
enum Shape {
    Text,
    Number,
    /// A whole number no further from zero than this.
    Whole(f64),
    Flag,
    Time,
    Action,
    Object {
        expected: &'static str,
        fields: &'static [Field],
    },
    List {
        expected: &'static str,
        item: &'static Shape,
    },
}

struct Field {
    name: &'static str,
    shape: Shape,
    optional: bool,
}

const fn field(name: &'static str, shape: Shape) -> Field {
    Field {
        name,
        shape,
        optional: false,
    }
}

const fn optional(name: &'static str, shape: Shape) -> Field {
    Field {
        name,
        shape,
        optional: true,
    }
}

const CELL_LIMIT: f64 = i32::MAX as f64;
/// `Number.MAX_SAFE_INTEGER`
const COUNT_LIMIT: f64 = 9_007_199_254_740_991.0;

const CELL: Shape = Shape::Object {
    expected: "a grid cell",
    fields: &[
        field("gx", Shape::Whole(CELL_LIMIT)),
        field("gy", Shape::Whole(CELL_LIMIT)),
    ],
};
const TIME: Field = field("time", Shape::Time);
const FROM_REF: Field = field("fromRef", Shape::Text);
const NEXT_REF: Field = field("nextRef", Shape::Text);
const OTHER_REF: Field = field("otherRef", Shape::Text);
const REAR: Field = field("rear", CELL);
const FRONT: Field = field("front", CELL);
const LOCATION: Field = field("location", Shape::Text);

const WARNING: Field = optional("warning", Shape::Flag);

const fn action_fields(kind: ActionKind) -> &'static [Field] {
    match kind {
        ActionKind::StartNew => {
            const { &[TIME, REAR, FRONT, optional("signallerControl", Shape::Flag)] }
        }
        ActionKind::StartNewShuttle => &[TIME, REAR, FRONT, OTHER_REF],
        ActionKind::StartFromSplit | ActionKind::StartNewService | ActionKind::StartFromShuttle => {
            &[TIME, FROM_REF]
        }
        ActionKind::StartShuttle => &[TIME, FROM_REF, OTHER_REF],
        ActionKind::Stop => {
            const {
                &[
                    LOCATION,
                    optional("arrive", Shape::Time),
                    optional("depart", Shape::Time),
                    optional("minDwellSeconds", Shape::Number),
                ]
            }
        }
        ActionKind::Pass => &[TIME, LOCATION],
        ActionKind::ChangeDirection => &[TIME],
        ActionKind::FrontSplit | ActionKind::RearSplit => {
            const {
                &[
                    TIME,
                    field("newRef", Shape::Text),
                    optional("massPercent", Shape::Number),
                    optional("powerPercent", Shape::Number),
                ]
            }
        }
        ActionKind::JoinedBy | ActionKind::FinishJoin | ActionKind::FinishShuttleRemainHere => {
            &[TIME, OTHER_REF]
        }
        ActionKind::ChangeDescription => const { &[TIME, field("description", Shape::Text)] },
        ActionKind::ChangeMaxSpeed => const { &[TIME, field("maxSpeedKmh", Shape::Number)] },
        ActionKind::FinishNewService | ActionKind::FinishToShuttle => &[TIME, NEXT_REF],
        ActionKind::FinishRemainHere => &[],
        ActionKind::FinishExit => {
            const {
                &[
                    TIME,
                    field(
                        "exits",
                        Shape::List {
                            expected: "a list of exits",
                            item: &CELL,
                        },
                    ),
                ]
            }
        }
        ActionKind::FinishShuttleNewService => &[TIME, NEXT_REF, OTHER_REF],
    }
}

const SERVICE: Shape = Shape::Object {
    expected: "a service",
    fields: &[
        field("ref", Shape::Text),
        optional("description", Shape::Text),
        optional(
            "train",
            Shape::Object {
                expected: "a train type",
                fields: &[
                    field("startSpeedKmh", Shape::Number),
                    field("maxSpeedKmh", Shape::Number),
                    field("massTonnes", Shape::Number),
                    field("brakeForceTonnes", Shape::Number),
                    field("powerKw", Shape::Number),
                    optional("signallerSpeedKmh", Shape::Number),
                ],
            },
        ),
        field(
            "actions",
            Shape::List {
                expected: "a list of actions",
                item: &Shape::Action,
            },
        ),
        optional(
            "repeat",
            Shape::Object {
                expected: "a repeat",
                fields: &[
                    field("intervalMinutes", Shape::Number),
                    field("headcodeIncrement", Shape::Whole(COUNT_LIMIT)),
                    field("count", Shape::Whole(COUNT_LIMIT)),
                ],
            },
        ),
    ],
};

const TIMETABLE: &[Field] = &[
    optional("title", Shape::Text),
    field("startTime", Shape::Time),
    field(
        "services",
        Shape::List {
            expected: "a list of services",
            item: &SERVICE,
        },
    ),
    optional(
        "comments",
        Shape::List {
            expected: "a list of comments",
            // why: a comment changes nothing on the railway, so one with a bad `above` goes to the end and the file still opens.
            item: &Shape::Object {
                expected: "a comment",
                fields: &[field("text", Shape::Text)],
            },
        },
    ),
];

#[derive(Clone, Copy)]
enum Step {
    Key(&'static str),
    Index(usize),
}

struct Issue {
    path: Vec<Step>,
    message: String,
}

#[derive(Default)]
struct Checker {
    path: Vec<Step>,
    issues: Vec<Issue>,
}

impl Checker {
    fn report(&mut self, message: impl Into<String>) {
        self.issues.push(Issue {
            path: self.path.clone(),
            message: message.into(),
        });
    }

    fn expected(&mut self, what: &str) {
        self.report(format!("expected {what}"));
    }

    fn at(&mut self, step: Step, check: impl FnOnce(&mut Self)) {
        self.path.push(step);
        check(self);
        self.path.pop();
    }

    fn fields(&mut self, object: &mut Map<String, Value>, fields: &[Field]) {
        for field in fields {
            self.at(Step::Key(field.name), |checker| {
                match object.get_mut(field.name) {
                    Some(value) => checker.check(value, &field.shape),
                    None if field.optional => {}
                    // why: "missing" reads better than a complaint about its type for a field left out of a hand-written file.
                    None => checker.report("missing"),
                }
            });
        }
    }

    /// Reports what does not fit, and rewrites clock text and whole numbers as the reader needs them.
    fn check(&mut self, value: &mut Value, shape: &Shape) {
        match shape {
            Shape::Text if !value.is_string() => self.expected("text"),
            Shape::Number if !value.is_number() => self.expected("a number"),
            Shape::Flag if !value.is_boolean() => self.expected("true or false"),
            Shape::Text | Shape::Number | Shape::Flag => {}
            Shape::Whole(limit) => self.whole(value, *limit),
            Shape::Time => self.time(value),
            Shape::Action => self.action(value),
            Shape::Object { expected, fields } => match value {
                Value::Object(object) => self.fields(object, fields),
                _ => self.expected(expected),
            },
            Shape::List { expected, item } => match value {
                Value::Array(items) => {
                    for (i, value) in items.iter_mut().enumerate() {
                        self.at(Step::Index(i), |checker| checker.check(value, item));
                    }
                }
                _ => self.expected(expected),
            },
        }
    }

    fn whole(&mut self, value: &mut Value, limit: f64) {
        match value.as_f64() {
            None => self.expected("a number"),
            Some(n) if n.fract() != 0.0 => self.expected("a whole number"),
            Some(n) if n.abs() > limit => {
                self.report(format!("must be within {}", js::number_to_string(limit)));
            }
            // why: the web app has one kind of number, so `34.0` is as good as `34`.
            Some(n) => *value = Value::from(n as i64),
        }
    }

    /// why: times are stored as seconds, but clock text is accepted so a file can be hand-edited.
    fn time(&mut self, value: &mut Value) {
        match value {
            Value::Number(n) if n.as_f64().is_some_and(|n| n < 0.0) => {
                self.report("must not be negative");
            }
            Value::Number(_) => {}
            Value::String(text) => match try_parse_sim_time(text) {
                Some(time) => *value = Value::from(time),
                None => self.expected("a clock time (HH:MM or HH:MM:SS)"),
            },
            _ => self.expected("a clock time or a number of seconds"),
        }
    }

    /// why: a kind this build does not know is refused, not dropped: a service silently missing its split would validate clean and then do the wrong thing on the railway.
    fn action(&mut self, value: &mut Value) {
        let Value::Object(object) = value else {
            return self.expected("an action");
        };
        let kind = match object.get("kind") {
            None => Err("missing".to_owned()),
            Some(Value::String(kind)) => kind
                .parse::<ActionKind>()
                .map_err(|_| format!("\"{kind}\" is not a known kind")),
            Some(_) => Err("expected text".to_owned()),
        };
        match kind {
            Ok(kind) => {
                self.fields(object, &[WARNING]);
                self.fields(object, action_fields(kind));
            }
            Err(message) => self.at(Step::Key("kind"), |checker| checker.report(message)),
        }
    }
}

/// why: the parsers quote what they could not read, line breaks and all.
pub(super) fn one_line(message: &str) -> String {
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn as_javascript_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.as_f64().map_or_else(String::new, js::number_to_string),
        Value::String(s) => s.clone(),
        Value::Array(items) => {
            let items: Vec<_> = items
                .iter()
                .map(|item| match item {
                    Value::Null => String::new(),
                    item => as_javascript_string(item),
                })
                .collect();
            items.join(",")
        }
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// why: a services list is routed to the timetable parser even when the file is not yet valid, so the error names the timetable rather than the railway.
pub fn is_timetable_document(input: &Value) -> bool {
    input.as_object().is_some_and(|file| {
        !file.contains_key("tracks") && file.get("services").is_some_and(Value::is_array)
    })
}

/// why: everything the editor and engine read is checked here, so a missing
/// field is refused at the door instead of surfacing later. Rules beyond shape
/// (times in order, cross-references, the map) belong to `validate`, which runs
/// on what this returns.
pub fn parse_timetable(input: Value) -> Result<Timetable, InvalidTimetableError> {
    // why: the version is checked first so an old or foreign file gets one clear message, not a list of every field that moved.
    let Value::Object(mut file) = input else {
        return Err(InvalidTimetableError(
            "The file is not a timetable.".to_owned(),
        ));
    };
    let version = file.get("version");
    if version.and_then(Value::as_f64) != Some(f64::from(SERIALIZED_TIMETABLE_VERSION)) {
        let found = version.map_or("undefined".to_owned(), as_javascript_string);
        return Err(InvalidTimetableError(format!(
            "Unsupported timetable version: {found} (expected {SERIALIZED_TIMETABLE_VERSION})."
        )));
    }
    file.insert("version".to_owned(), SERIALIZED_TIMETABLE_VERSION.into());

    let mut checker = Checker::default();
    checker.fields(&mut file, TIMETABLE);
    if !checker.issues.is_empty() {
        let more = checker.issues.len().saturating_sub(MAX_LISTED_ISSUES);
        let mut listed: Vec<String> = checker
            .issues
            .iter()
            .take(MAX_LISTED_ISSUES)
            .map(|issue| format!("{}: {}", describe_path(&issue.path, &file), issue.message))
            .collect();
        if more > 0 {
            listed.push(format!("…and {more} more"));
        }
        return Err(invalid(&listed.join("; ")));
    }

    let comments = file.remove("comments");
    let mut timetable: Timetable =
        serde_json::from_value(Value::Object(file)).map_err(|error| invalid(&error.to_string()))?;
    timetable.comments = read_comments(comments, timetable.services.len());
    Ok(timetable)
}

fn invalid(problems: &str) -> InvalidTimetableError {
    InvalidTimetableError(format!("The file is not a valid timetable. {problems}"))
}

/// why: an odd `above` in a hand-edited file ends up at the nearest place there is.
fn read_comments(comments: Option<Value>, services: usize) -> Vec<TimetableComment> {
    let Some(Value::Array(comments)) = comments else {
        return Vec::new();
    };
    let mut placed: Vec<(f64, String)> = comments
        .iter()
        .filter_map(|comment| {
            let above = comment.get("above").and_then(Value::as_f64);
            let text = comment.get("text")?.as_str()?;
            Some((above.unwrap_or(f64::INFINITY), text.to_owned()))
        })
        .collect();
    placed.sort_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    placed
        .into_iter()
        .map(|(above, text)| TimetableComment {
            text,
            above: above.ceil().clamp(0.0, services as f64) as usize,
        })
        .collect()
}

/// why: `services.3.actions.0.rear.gy` means little to someone editing a timetable; `action 1 of "1A01", rear.gy` points at the line to fix.
fn describe_path(path: &[Step], file: &Map<String, Value>) -> String {
    let dotted = |steps: &[Step]| {
        let steps: Vec<_> = steps
            .iter()
            .map(|step| match step {
                Step::Key(key) => (*key).to_owned(),
                Step::Index(i) => i.to_string(),
            })
            .collect();
        steps.join(".")
    };
    let [Step::Key("services"), Step::Index(service), rest @ ..] = path else {
        return dotted(path);
    };
    let reference = file
        .get("services")
        .and_then(|services| services.get(*service)?.get("ref")?.as_str());
    let name = match reference {
        Some(reference) => format!("\"{reference}\""),
        None => format!("service {}", service + 1),
    };
    match rest {
        [] => name,
        [Step::Key("actions"), Step::Index(action), rest @ ..] => {
            let owner = format!("action {} of {name}", action + 1);
            if rest.is_empty() {
                owner
            } else {
                format!("{owner}, {}", dotted(rest))
            }
        }
        _ => format!("{name}, {}", dotted(rest)),
    }
}
