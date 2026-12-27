//! Works each train through its timetable.
//!
//! why: the runner never moves a train. It decides when a train may go and
//! where it next stops, and listens for what the train reports.

mod arrivals;
mod commands;
mod dispatch;
mod dwelling;
mod joins;
mod places;
mod rows;
mod shuttles;
mod splits;
mod working;

pub use arrivals::{arrive_at, on_enter_location, on_left_railway, on_stopped};
pub use dispatch::{
    Entrant, NewTrainStart, dispatch_due, expand_runs, next_entrants, next_exit_arrivals, run_due,
    starting_under_signaller, train_for_run, upcoming_trains,
};
pub use dwelling::{Departure, expected_departure, work_dwelling};
pub use joins::merge_train_into;
pub use places::reverse;
pub use rows::{
    next_action_text, timetable_entries, timetable_step_state, train_timetable_rows,
    working_timetable_rows,
};
pub use shuttles::{NewService, ServiceHandover, become_service, handover_target};
pub use working::{NextStop, actions_of, has_arrived, is_command, next_stop, stop_target};
