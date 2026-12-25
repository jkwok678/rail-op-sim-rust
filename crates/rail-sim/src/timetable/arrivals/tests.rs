use rail_core::timetable::Service;
use serde_json::json;

use super::on_left_railway;
use crate::context::testing::{Bench, SIX, train};
use crate::fixtures::timetable;
use crate::graph::{NodeId, Seg};
use crate::service_index::index_services;
use crate::types::{ActionReminder, TrainId};

#[test]
fn a_train_that_leaves_early_misses_what_it_skipped_and_still_gives_the_exit_reminder() {
    let service: Service = serde_json::from_value(json!({
        "ref": "1A01",
        "actions": [
            {"kind": "stop", "location": "Barton", "arrive": SIX},
            {"kind": "finishExit", "time": SIX, "exits": [{"gx": 2, "gy": 0}]},
        ],
    }))
    .unwrap();
    let mut bench = Bench::new("X-X");
    bench.services = index_services(&timetable(vec![service]));
    let mut leaving = train(1);
    leaving.action_reminders = vec![ActionReminder {
        service: "1A01".to_owned(),
        index: 1,
        departure: false,
    }];
    bench.state.trains.push(leaving);
    let exit = Seg {
        node: NodeId(2),
        entry: 3,
        exit: 5,
    };
    on_left_railway(&mut bench.ctx(), TrainId(1), exit);
    assert_eq!(
        bench.log_texts(),
        [
            "06:00:00 ERROR: 1A01 missed its stop at Barton",
            "06:00:00 REMINDER: 1A01 left railway at (2, 0) on time",
        ]
    );
    assert_eq!(bench.state.counters.missed_stops, 1.0);
}
