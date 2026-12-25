//! Reminders the player sets on actions still to come.

use rail_core::map::RailMap;
use rail_core::timetable::{Action, ChangeMaxSpeed};

use crate::fixtures::actions::*;
use crate::fixtures::play::*;
use crate::fixtures::*;
use crate::types::SimCommand::*;
use crate::types::{ActionReminder, CommandResult, LogLevel, LogLine, SimCommand, TrainId};

fn two_stations() -> RailMap {
    named_line("X-P-P-X", &[(&[2], "Ashfield"), (&[4], "Barton")])
}

const STOP: i64 = 1;
const PASS: i64 = 2;
const EXIT: i64 = 3;

fn through() -> Vec<Action> {
    vec![
        start("06:00", 0, 1),
        stop("Ashfield", "06:01", "06:02"),
        pass("Barton", "06:03"),
        finish_exit("06:05", 6),
    ]
}

fn started_for(actions: Vec<Action>, seconds: f64) -> (Session, TrainId) {
    let s = run_for(&two_stations(), vec![service("1A01", actions)], seconds);
    let id = s.headed("1A01");
    (s, id)
}

fn started(actions: Vec<Action>) -> (Session, TrainId) {
    started_for(actions, 10.0)
}

fn remind(train_id: TrainId, index: i64) -> SimCommand {
    SetActionReminder {
        train_id,
        index,
        departure: false,
    }
}

fn remind_departure(train_id: TrainId, index: i64) -> SimCommand {
    SetActionReminder {
        train_id,
        index,
        departure: true,
    }
}

fn reminder(index: usize, departure: bool) -> ActionReminder {
    ActionReminder {
        service: "1A01".to_owned(),
        index,
        departure,
    }
}

/// The reminders raised, without their times, as trains run ahead of the booked ones.
fn raised(lines: &[LogLine]) -> Vec<&str> {
    let texts = lines.iter().filter_map(|l| l.text.get(9..));
    texts.filter(|text| text.contains("REMINDER")).collect()
}

fn says(lines: &[LogLine], text: &str) -> bool {
    lines.iter().any(|l| l.text.contains(text))
}

fn run_until_at_ashfield(s: &mut Session) -> TrainId {
    for _ in 0..200 {
        s.advance(1.0);
        let train = s.state().trains.iter().next();
        if let Some(train) = train.filter(|t| t.working.at.as_deref() == Some("Ashfield")) {
            return train.id;
        }
    }
    panic!("never came to Ashfield");
}

#[test]
fn a_reminder_takes_the_place_of_the_normal_line_and_counts_as_usual() {
    let (mut plain, _) = started(through());
    plain.advance(600.0);
    let (mut chosen, id) = started(through());
    chosen.order(remind(id, PASS));
    chosen.advance(600.0);

    let lines = chosen.drain_log();
    let found: Vec<_> = lines
        .iter()
        .filter(|l| l.text.contains("REMINDER"))
        .collect();
    let [line] = found[..] else {
        panic!("not one reminder: {found:?}");
    };
    assert_eq!(line.level, LogLevel::Info);
    assert!(line.text[9..].starts_with("REMINDER: 1A01 passed Barton "));
    let shown = line.text.replace(" REMINDER:", ":");
    assert_eq!(line.screen.as_ref(), Some(&shown));
    assert_eq!(chosen.state().counters, plain.state().counters);
    assert_eq!(lines.len(), plain.drain_log().len() + 1);
}

#[test]
fn the_log_says_when_a_reminder_was_set() {
    let (mut s, id) = started(through());
    s.order(remind(id, PASS));
    let lines = s.drain_log();
    let set = lines.last().unwrap();
    let text = "06:00:10: 1A01 Reminder set at event '06:03 pass Barton'.";
    assert_eq!((set.text.as_str(), &set.screen), (text, &None));
}

#[test]
fn a_reminder_is_raised_once_on_the_first_line_of_its_action() {
    let (mut s, id) = started(through());
    s.order(remind(id, STOP));
    s.advance(100.0);
    assert!(s.train(id).action_reminders.is_empty());
    s.advance(500.0);
    let lines = s.drain_log();
    assert_eq!(
        raised(&lines),
        ["REMINDER: 1A01 arrived at Ashfield on time"]
    );
    assert!(says(&lines, "departed from Ashfield"));
}

fn assert_raised_on_departure(s: &mut Session) {
    s.advance(600.0);
    let lines = s.drain_log();
    let raised = raised(&lines);
    assert_eq!(raised.len(), 1);
    assert!(raised[0].starts_with("REMINDER: 1A01 departed from Ashfield"));
    assert!(says(&lines, "'06:02 dep Ashfield'"));
}

#[test]
fn a_reminder_on_the_departure_is_raised_there_alone() {
    let (mut s, id) = started(through());
    s.order(remind_departure(id, STOP));
    assert_raised_on_departure(&mut s);
}

#[test]
fn a_reminder_set_after_the_train_arrived_is_due_at_the_departure() {
    let (mut s, _) = started(through());
    let id = run_until_at_ashfield(&mut s);
    s.order(remind(id, STOP));
    assert_eq!(s.train(id).action_reminders, [reminder(1, true)]);
    assert_raised_on_departure(&mut s);
}

#[test]
fn a_reminder_is_raised_for_the_exit_and_for_a_train_that_stays() {
    let (mut s, id) = started(through());
    s.order(remind(id, EXIT));
    s.advance(600.0);
    let lines = s.drain_log();
    let left = "REMINDER: 1A01 left railway at (6, 0) ";
    assert!(raised(&lines)[0].starts_with(left));

    let (mut s, id) = started(vec![
        start("06:00", 0, 1),
        arrive("Ashfield", "06:01"),
        remain_here(),
    ]);
    s.order(remind(id, 2));
    s.advance(300.0);
    let lines = s.drain_log();
    assert_eq!(raised(&lines), ["REMINDER: 1A01 terminated at Ashfield"]);
    let [shown] = on_screen(&lines)[..] else {
        panic!("not one line on screen");
    };
    assert!(shown.starts_with("06:"));
    assert_eq!(&shown[8..], ": 1A01 terminated at Ashfield");
}

#[test]
fn a_reminder_is_not_raised_for_an_action_the_train_went_past() {
    let (mut s, id) = started(through());
    s.order(remind(id, STOP));
    // why: skipping and a missed stop both leave the working past the action, which is all that matters here.
    s.train_mut(id).working.index = 2;
    s.advance(600.0);
    let none: [&str; 0] = [];
    assert_eq!(raised(&s.drain_log()), none);
}

#[test]
fn a_reminder_on_a_change_of_service_is_raised_by_it() {
    let services = vec![
        service(
            "1A01",
            vec![
                start("06:00", 0, 1),
                arrive("Ashfield", "06:01"),
                finish_new_service("06:05", "1B01"),
            ],
        ),
        takeover(
            "1B01",
            vec![start_new_service("06:05", "1A01"), remain_here()],
        ),
    ];
    let mut s = run_for(&two_stations(), services, 5.0);
    let id = s.headed("1A01");
    s.order(remind(id, 2));
    s.advance(400.0);
    let became = "REMINDER: 1A01 became new service 1B01 at Ashfield";
    assert_eq!(raised(&s.drain_log()), [became]);
    assert!(s.train(id).action_reminders.is_empty());
}

#[test]
fn reminders_go_when_a_follow_on_is_taken_early_even_if_the_train_comes_back_to_the_service() {
    let services = vec![
        service(
            "1A01",
            vec![
                start("06:00", 0, 1),
                arrive("Ashfield", "06:01"),
                pass("Barton", "06:05"),
                finish_new_service("06:08", "1B01"),
            ],
        ),
        takeover(
            "1B01",
            vec![
                start_new_service("06:08", "1A01"),
                arrive("Ashfield", "06:09"),
                finish_new_service("06:10", "1A01"),
            ],
        ),
    ];
    let mut s = run_for(&two_stations(), services, 0.0);
    let id = run_until_at_ashfield(&mut s);
    s.order(remind(id, PASS));
    assert_eq!(s.train(id).action_reminders, [reminder(2, false)]);
    s.order(BecomeNewService { train_id: id });
    assert_eq!(s.train(id).working.service, "1B01");
    assert!(s.train(id).action_reminders.is_empty());

    s.advance(1000.0);
    let lines = s.drain_log();
    assert!(says(&lines, "passed Barton"));
    assert!(raised(&lines).is_empty());
}

#[test]
fn a_shuttle_turn_raises_its_own_reminder_and_drops_the_rest() {
    let slower = Action::ChangeMaxSpeed(ChangeMaxSpeed {
        warning: None,
        time: t("06:04"),
        max_speed_kmh: 80.0,
    });
    let shuttle = service(
        "1A01",
        vec![
            start_shuttle(0, 1, "1A01"),
            arrive("Ashfield", "06:01"),
            pass("Barton", "06:03"),
            slower,
            finish_shuttle("06:05", "1A01"),
        ],
    );
    let mut s = run_for(&two_stations(), vec![repeated(shuttle, 5.0, 1, 1)], 0.0);
    let id = run_until_at_ashfield(&mut s);
    s.order(remind(id, PASS));
    s.order(remind(id, 4));
    // why: skipping the pass while dwelling leaves its reminder unfired until the shuttle turns.
    s.order(SkipActions {
        train_id: id,
        to_index: 3,
    });
    assert_eq!(s.train(id).action_reminders.len(), 2);
    for _ in 0..300 {
        if s.train(id).working.repeat == 0 {
            s.advance(1.0);
        }
    }
    assert_eq!(s.train(id).working.repeat, 1);
    assert!(s.train(id).action_reminders.is_empty());

    s.advance(600.0);
    let lines = s.drain_log();
    let became = "REMINDER: 1A01 became new service 1A02 at Ashfield";
    assert_eq!(raised(&lines), [became]);
    assert!(says(&lines, "passed Barton"));
}

#[test]
fn a_reminder_belongs_to_the_train_and_not_to_a_later_repeat() {
    let services = vec![repeated(service("1A01", through()), 10.0, 1, 1)];
    let mut s = run_for(&two_stations(), services, 30.0);
    let id = s.headed("1A01");
    s.order(remind(id, PASS));
    s.advance(1800.0);
    let lines = s.drain_log();
    assert!(says(&lines, "1A02 passed Barton"));
    assert_eq!(raised(&lines), ["REMINDER: 1A01 passed Barton on time"]);
}

#[test]
fn a_reminder_is_refused_where_it_could_not_be_raised() {
    let mut warned_stop = through();
    warned_stop[1] = warned(&warned_stop[1]);
    let join = vec![start("06:00", 0, 1), finish_join("06:05", "1B01")];
    let gone = "That action has already happened or is not in the timetable.";
    for (actions, index, why) in [
        (
            warned_stop,
            STOP,
            "There is already a warning at this action, so a reminder is not needed.",
        ),
        (
            join,
            1,
            "Reminders cannot be given for a join. Set one on 'joined by' for the joining train.",
        ),
        (through(), 0, gone),
        (through(), 9, gone),
    ] {
        let (mut s, id) = started(actions);
        s.refused(remind(id, index), why);
    }

    let (mut s, id) = started(through());
    let one_time = "That action has no separate departure.";
    s.refused(remind_departure(id, PASS), one_time);
    s.refused(remind(TrainId(99), PASS), "Train not found.");
    s.take_control(id);
    let control = "Restore timetable control before setting a reminder.";
    s.refused(remind(id, PASS), control);
}

#[test]
fn a_reminder_is_set_on_a_moving_train_and_only_once() {
    let (mut s, id) = started_for(through(), 20.0);
    assert!(s.train(id).speed > 0.0);
    let reminder = Some("hold".to_owned());
    s.order(SetReminder {
        train_id: id,
        reminder,
    });
    s.order(remind(id, PASS));
    let again = s.handle(remind(id, PASS));
    let already = CommandResult::done_saying("A reminder is already set at this action.");
    assert_eq!(again, already);
    assert_eq!(s.train(id).action_reminders.len(), 1);
    assert_eq!(s.train(id).reminder.as_deref(), Some("hold"));
}
