//! Trains joined by the signaller.

use crate::fixtures::*;
use crate::types::SimCommand::*;
use crate::types::{TrainControl, TrainId, TrainStatus, WaitReason};

/// Both stand still under signaller control, the second right behind the first.
fn standing_pair() -> (Session, TrainId, TrainId) {
    let mut s = session(&line("X------X"));
    let ahead = s.add_train(cell(4, 0), cell(5, 0));
    let behind = s.add_train(cell(2, 0), cell(3, 0));
    s.take_control(ahead);
    s.take_control(behind);
    (s, ahead, behind)
}

fn note(s: &mut Session, train_id: TrainId, text: &str) {
    let reminder = Some(text.to_owned());
    s.order(SetReminder { train_id, reminder });
}

#[test]
fn both_trains_must_be_under_signaller_control() {
    let (mut s, ahead, behind) = standing_pair();
    s.order(Run);
    assert_eq!((s.train(ahead).speed, s.train(behind).speed), (0.0, 0.0));
    s.order(RestoreTimetable { train_id: ahead });
    let join = SignallerJoin { train_id: behind };
    let control = "The train ahead must be under signaller control before joining.";
    s.refused(join.clone(), control);

    s.take_control(ahead);
    note(&mut s, behind, "Couple");
    s.order(join);
    assert_eq!(s.state().trains.ids(), [ahead]);
    let joined = s.train(ahead);
    assert_eq!((joined.length_m, joined.mass_kg), (400.0, 400_000.0));
    assert_eq!(joined.reminder.as_deref(), Some("Couple"));
    assert!(matches!(joined.control, TrainControl::Signaller { .. }));
    assert_eq!(joined.wait, Some(WaitReason::Signaller));
}

#[test]
fn both_reminders_and_the_lower_speed_limit_are_kept() {
    let (mut s, ahead, behind) = standing_pair();
    for (train, text, limit) in [
        (ahead, "Hold at Barton", 20.0),
        (behind, "No heating", 10.0),
    ] {
        note(&mut s, train, text);
        s.train_mut(train).signaller_max_speed = Some(limit);
    }
    s.order(SignallerJoin { train_id: behind });
    let joined = s.train(ahead);
    assert_eq!(
        joined.reminder.as_deref(),
        Some("Hold at Barton; No heating")
    );
    assert_eq!(joined.signaller_max_speed, Some(10.0));
}

#[test]
fn a_train_that_faces_the_one_joining_it_is_turned_round() {
    let (mut s, ahead, behind) = standing_pair();
    s.order(ChangeDirection { train_id: ahead });
    assert_eq!(s.front_cell(ahead), cell(4, 0));
    s.order(SignallerJoin { train_id: behind });
    assert_eq!(s.state().trains.ids(), [ahead]);
    assert_eq!(s.train(ahead).segs.len(), 4);
    assert_eq!(s.front_cell(ahead), cell(5, 0));
}

#[test]
fn a_train_does_not_join_a_wreck_or_a_moving_train() {
    let wrecked = |status| move |s: &mut Session, id| s.train_mut(id).status = status;
    let refuse = |change: &dyn Fn(&mut Session, TrainId), why: &str| {
        let (mut s, ahead, behind) = standing_pair();
        change(&mut s, ahead);
        s.refused(SignallerJoin { train_id: behind }, why);
        assert_eq!(s.state().trains.len(), 2);
    };
    refuse(
        &wrecked(TrainStatus::Crashed),
        "Cannot join to a crashed train.",
    );
    refuse(
        &wrecked(TrainStatus::Derailed),
        "Cannot join to a derailed train.",
    );
    refuse(
        &|s, id| s.train_mut(id).speed = 5.0,
        "The train ahead must be stopped before joining.",
    );
}

#[test]
fn a_train_joins_only_one_right_ahead_and_only_when_stopped() {
    let (mut s, ahead, _) = standing_pair();
    let join = SignallerJoin { train_id: ahead };
    let alone = "There is no train immediately ahead to join.";
    s.refused(join.clone(), alone);
    s.train_mut(ahead).speed = 5.0;
    s.refused(join, "Train must be stopped before joining.");
}
