use rail_core::timetable::Cell;
use rail_sim::view_types::{ActionDueView, ActionPlace, Due, SimView, TrainView};

use super::*;
use crate::test_fixtures::{seg, sim_view, train_view};

#[test]
fn says_how_soon_each_is_due() {
    let labels = [Due::Now, Due::Minutes(0.0), Due::Minutes(12.0)].map(due_label);
    assert_eq!(labels, ["Now", "<1 min", "12 min"]);
}

#[test]
fn marks_a_delayed_train_and_one_due_now() {
    let view = SimView {
        actions_due: vec![ActionDueView {
            headcode: "1A01".to_owned(),
            due: Due::Now,
            place: ActionPlace::Exit(Cell { gx: 4, gy: 5 }),
            delayed: true,
        }],
        ..sim_view()
    };
    let rows = action_rows(Some(&view));
    let row = rows.first().map(|r| (r.headcode.as_str(), r.urgent));
    assert_eq!(row, Some(("1A01+", true)));
    assert!(action_rows(None).is_empty());
}

#[test]
fn finds_the_cell_of_an_exit_or_a_trains_front() {
    let train = TrainView {
        segs: vec![seg(1, 0, 0.0, 1.0), seg(2, 0, 0.0, 0.5)],
        ..train_view()
    };
    let id = train.id;
    let view = SimView {
        trains: vec![train],
        ..sim_view()
    };
    assert_eq!(
        action_cell(ActionPlace::Train { train_id: id }, &view),
        Some((2, 0))
    );
    assert_eq!(
        action_cell(ActionPlace::Exit(Cell { gx: 4, gy: 5 }), &view),
        Some((4, 5))
    );
    assert_eq!(
        action_cell(ActionPlace::Train { train_id: id }, &sim_view()),
        None
    );
}
