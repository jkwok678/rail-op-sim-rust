//! The words for the clock and for what a train is doing.

use rail_core::js;
use rail_core::timetable::format_sim_time;
use rail_sim::types::{RunState, TrainStatus, WaitReason};
use rail_sim::view_types::{SimView, TrainView};

pub fn run_label(run: Option<RunState>) -> &'static str {
    match run {
        Some(RunState::Running) => "Running",
        Some(RunState::Paused) => "Paused",
        Some(RunState::Prestart) => "Ready to start",
        None => "Loading",
    }
}

/// why: ⅛, ¼ and ½ are written as fractions, and 1/16 has no single glyph; every other speed is a plain multiple.
pub fn speed_label(speed: f64) -> String {
    let fraction = match speed {
        0.0625 => "1/16",
        0.125 => "⅛",
        0.25 => "¼",
        0.5 => "½",
        _ => return format!("×{}", js::number_to_string(speed)),
    };
    format!("×{fraction}")
}

fn waiting(wait: WaitReason) -> &'static str {
    match wait {
        WaitReason::Signal => "At signal",
        WaitReason::Train => "Behind train",
        WaitReason::Buffers => "At buffers",
        WaitReason::Station => "At platform",
        WaitReason::Signaller => "Signaller hold",
        WaitReason::Power => "No power",
    }
}

/// Crashed or derailed.
pub fn is_wrecked(status: TrainStatus) -> bool {
    matches!(status, TrainStatus::Crashed | TrainStatus::Derailed)
}

/// why: a wreck or a passed signal matters more than the failure, as in RailOS.
pub fn shows_failure(train: &TrainView) -> bool {
    train.failed && train.status != TrainStatus::Spad && !is_wrecked(train.status)
}

pub fn train_status_label(train: &TrainView) -> String {
    if shows_failure(train) {
        return "Failed".to_owned();
    }
    let label = match train.status {
        TrainStatus::Running => {
            return format!("{} km/h", js::number_to_string(js::round(train.speed_kmh)));
        }
        TrainStatus::Dwelling => "At platform",
        TrainStatus::Waiting => train.wait.map_or("Waiting", waiting),
        TrainStatus::Spad => "SPAD",
        TrainStatus::Crashed => "Crashed",
        TrainStatus::Derailed => "Derailed",
        TrainStatus::Finished => "Finished",
    };
    label.to_owned()
}

pub fn needs_attention(train: &TrainView) -> bool {
    train.signaller_control
        || train.failed
        || train.status == TrainStatus::Spad
        || is_wrecked(train.status)
        || (train.status == TrainStatus::Waiting
            && matches!(train.wait, Some(WaitReason::Signal | WaitReason::Power)))
}

/// The status bar's clock, such as "· 06:00:00 ×1 — Running".
pub fn status_clock_text(view: &SimView) -> String {
    format!(
        "· {} {} — {}",
        format_sim_time(view.time, true),
        speed_label(view.speed),
        run_label(Some(view.run))
    )
}

#[cfg(test)]
mod tests;
