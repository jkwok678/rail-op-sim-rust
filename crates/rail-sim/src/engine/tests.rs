mod actions_due;
mod calling_on;
mod clock;
mod clock_jump;
mod control;
mod control_joins;
mod control_reversals;
mod control_services;
mod crossings;
mod delays;
mod departures;
mod diagonals;
mod expand_repeats;
mod failures;
mod manual_crossings;
mod messages;
mod reload;
mod reminders;
mod resumed_session;
mod route_cancel;
mod route_lock;
mod route_lock_hold;
mod routes;
mod scoring;
mod screen_warnings;
mod service_index;
mod signal_failures;
mod signaller;
mod snapshot;
mod speed_restrictions;
mod timetable;
mod timetable_faults;
mod timetable_splits;
mod train_failure_joins;
mod train_failures;
mod train_rules;
mod trains;
mod unreached;
mod warnings;

use crate::fixtures::{cell, line, session};
use crate::types::SimCommand;

#[test]
fn a_train_moves_only_while_the_clock_runs() {
    let mut s = session(&line("X-----X"));
    let id = s.add_train(cell(0, 0), cell(1, 0));
    s.advance(10.0);
    assert_eq!(s.train(id).speed, 0.0);
    s.handle(SimCommand::Run);
    s.advance(20.0);
    assert!(s.train(id).speed > 0.0);
    assert!(s.front_cell(id).gx > 1);
}
