use rail_sim::types::{TrainTimetableRow, TrainTimetableSplit};
use rail_sim::view_types::TrainView;

use super::*;
use crate::test_fixtures::train_view;

fn row(time: Option<&str>, label: &str) -> TrainTimetableRow {
    TrainTimetableRow {
        time: time.map(str::to_owned),
        label: label.to_owned(),
        split: None,
    }
}

fn rows() -> Vec<TrainTimetableRow> {
    let stop = TrainTimetableRow {
        split: Some(Box::new(TrainTimetableSplit {
            arrival: row(Some("06:10"), "arr Barton"),
            departure: row(Some("06:12"), "dep Barton"),
        })),
        ..row(Some("06:10"), "Barton")
    };
    vec![
        row(Some("06:00"), "start"),
        stop,
        row(None, "pass Cove"),
        row(Some("06:30"), "exit"),
    ]
}

fn listed(choices: &[ActionChoice]) -> Vec<String> {
    choices
        .iter()
        .map(|c| format!("{} {} {}", c.action, c.time, c.label))
        .collect()
}

#[test]
fn skips_only_to_later_actions_short_of_the_last() {
    assert_eq!(
        listed(&skip_choices(&train_view(), &rows())),
        ["1 06:10 Barton", "2 — pass Cove"]
    );
    assert!(skip_choices(&train_view(), &[]).is_empty());
}

#[test]
fn offers_a_stop_to_arrive_and_to_leave() {
    let train = TrainView {
        timetable_index: 1,
        ..train_view()
    };
    assert_eq!(
        listed(&reminder_choices(&train, &rows())),
        [
            "1 06:10 arr Barton",
            "1 06:12 dep Barton",
            "2 — pass Cove",
            "3 06:30 exit"
        ]
    );
    let arrived = TrainView {
        arrived: true,
        ..train
    };
    assert_eq!(
        listed(&reminder_choices(&arrived, &rows())).first(),
        Some(&"1 06:12 dep Barton".to_owned())
    );
}

#[test]
fn words_each_dialog() {
    let train = TrainView {
        follow_on_service_ref: Some("2B02".to_owned()),
        ..train_view()
    };
    let text = train_dialog_text(TrainDialogKind::BecomeNewService, &train);
    assert_eq!(
        text.description,
        "Skip remaining events on 1A01 and become follow-on service 2B02 at this location?"
    );
    assert_eq!(text.confirm, "Become 2B02");
    let none = train_dialog_text(TrainDialogKind::BecomeNewService, &train_view());
    assert_eq!(
        none.description,
        "No follow-on service is available at this location."
    );
    assert_eq!(none.confirm, "Become service");
    let remove = train_dialog_text(TrainDialogKind::RemoveTrain, &train_view());
    assert_eq!(
        remove.description,
        "1A01 will be removed from the railway. Proceed?"
    );
    assert!(remove.destructive);
}

#[test]
fn sends_what_was_chosen() {
    let train = train_view();
    let train_id = train.id;
    let choices = reminder_choices(&train, &rows());
    assert_eq!(
        dialog_command(
            TrainDialogKind::SetActionReminder,
            &train,
            choices.get(2),
            ""
        ),
        Some(SimCommand::SetActionReminder {
            train_id,
            index: 1,
            departure: true
        })
    );
    assert_eq!(
        dialog_command(TrainDialogKind::SkipActions, &train, None, ""),
        None
    );
    assert_eq!(
        dialog_command(TrainDialogKind::BecomeNewService, &train, None, ""),
        None
    );
}

#[test]
fn trims_a_note_and_clears_a_blank_one() {
    let train_id = train_view().id;
    for (typed, reminder) in [("  hold  ", Some("hold")), ("   ", None)] {
        assert_eq!(
            note_command(train_id, typed),
            SimCommand::SetReminder {
                train_id,
                reminder: reminder.map(str::to_owned)
            }
        );
    }
}
