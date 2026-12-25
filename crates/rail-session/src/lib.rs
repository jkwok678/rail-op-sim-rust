//! Operating a railway without a window: the engine's thread, what the session holds, saves and texts.

pub mod actions_due;
pub mod attention_lights;
pub mod autosave;
pub mod dialog_text;
pub mod disruption_settings;
pub mod documents;
pub mod engine_thread;
pub mod exit_info;
pub mod failure_text;
pub mod file_stamp;
pub mod hover;
pub mod log_lines;
pub mod messages;
pub mod operate_art;
pub mod operate_geometry;
pub mod operate_input;
pub mod operate_panel;
pub mod operate_text;
pub mod performance_log;
pub mod performance_summary;
pub mod plural;
pub mod saves;
pub mod session;
pub mod shortcuts;
pub mod timetable_export;
pub mod track_info;
pub mod train_dialogs;
pub mod train_info;
pub mod train_menu;
pub mod train_motion;
pub mod tutorials;

#[cfg(test)]
pub(crate) mod test_fixtures;
