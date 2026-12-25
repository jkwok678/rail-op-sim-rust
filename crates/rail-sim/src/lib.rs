//! The engine: commands in, views and a log out. No interface code and no I/O.

pub mod actions_due;
pub mod calling_on;
pub mod chances;
pub mod clock;
pub mod context;
pub mod control;
pub mod crossings;
pub mod delays;
pub mod disruptions;
pub mod engine;
pub mod failures;
pub mod graph;
pub mod lateness;
pub mod log;
pub mod messages;
pub mod occupancy;
pub mod random;
pub mod reminders;
pub mod route_cancel;
pub mod route_lock;
pub mod routes;
pub mod score;
pub mod service_index;
pub mod signalling;
pub mod snapshot;
pub mod speed_restrictions;
pub mod timetable;
pub mod train_failures;
pub mod trains;
pub mod types;
pub mod view;
pub mod view_types;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
pub(crate) mod invariants;
#[cfg(test)]
mod scenarios;
