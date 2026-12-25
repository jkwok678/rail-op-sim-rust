//! What the signaller orders a train to do.

mod movement;
mod orders;
mod reminder_orders;
mod service_orders;

use rail_core::timetable::Action;

pub use movement::{TrainAhead, train_just_ahead};
pub use orders::can_restore_timetable;
pub use service_orders::{FollowOnCandidate, available_follow_on_service};

use crate::context::RunnerContext;
use crate::graph::RailGraph;
use crate::trains::is_wrecked;
use crate::types::{CommandResult, SimCommand, SimState, Train, TrainId, TrainStatus};

/// Why a command is refused.
type Refusal = String;

/// What a command that went ahead has to say, or why it was refused.
type Outcome = Result<CommandResult, Refusal>;

const NO_POWER: &str = "The train has no power.";
const NOT_FOUND: &str = "Train not found.";

fn refuse<T>(why: impl Into<String>) -> Result<T, Refusal> {
    Err(why.into())
}

/// why: `None` when the train still runs.
fn wreck_refusal(train: &Train, cannot: &str) -> Option<Refusal> {
    if !is_wrecked(train) {
        return None;
    }
    let kind = if train.status == TrainStatus::Derailed {
        "Derailed"
    } else {
        "Crashed"
    };
    Some(format!("{kind} trains cannot {cannot}."))
}

fn front_location<'a>(graph: &'a RailGraph, train: &Train) -> Option<&'a str> {
    graph[train.segs.last()?.node].location.as_deref()
}

fn controllable<'a>(
    state: &'a mut SimState,
    train: TrainId,
    cannot: &str,
) -> Result<&'a mut Train, Refusal> {
    let Some(train) = state.trains.find_mut(train) else {
        return refuse(NOT_FOUND);
    };
    match wreck_refusal(train, cannot) {
        Some(wrecked) => Err(wrecked),
        None => Ok(train),
    }
}

/// The train is no longer where it stood in its timetable.
fn forget_stop(train: &mut Train) {
    train.working.at = None;
    train.working.arrived_at = None;
    train.working.release_at = None;
}

/// The actions from one place in a service up to another, or none if that is not further on.
fn actions_between(actions: &[Action], from: usize, to: usize) -> &[Action] {
    actions.get(from..to.min(actions.len())).unwrap_or(&[])
}

/// why: `None` when `cmd` is not a train command, so the engine can try the route commands.
pub fn handle_train_command(
    ctx: &mut RunnerContext<'_>,
    cmd: &SimCommand,
) -> Option<CommandResult> {
    let outcome = match *cmd {
        SimCommand::TakeControl { train_id } => orders::take_control(ctx, train_id),
        SimCommand::RestoreTimetable { train_id } => orders::restore_timetable(ctx, train_id),
        SimCommand::MoveForwards { train_id } => orders::move_forwards(ctx, train_id),
        SimCommand::Stop { train_id } => orders::stop_train(ctx, train_id),
        SimCommand::ChangeDirection { train_id } => movement::change_direction(ctx, train_id),
        SimCommand::StepForward { train_id } => movement::step_forward(ctx, train_id),
        SimCommand::PassRed { train_id } => movement::pass_red(ctx, train_id),
        SimCommand::RemoveTrain { train_id } => orders::remove_train(ctx, train_id),
        SimCommand::SignallerJoin { train_id } => movement::signaller_join(ctx, train_id),
        SimCommand::SkipActions { train_id, to_index } => {
            service_orders::skip_actions(ctx, train_id, to_index)
        }
        SimCommand::BecomeNewService { train_id } => {
            service_orders::become_new_service(ctx, train_id)
        }
        SimCommand::SetReminder {
            train_id,
            ref reminder,
        } => reminder_orders::set_reminder(ctx, train_id, reminder.as_deref()),
        SimCommand::SetActionReminder {
            train_id,
            index,
            departure,
        } => reminder_orders::set_action_reminder(ctx, train_id, index, departure),
        SimCommand::RepairTrain { train_id } => orders::repair_train(ctx, train_id),
        SimCommand::Run
        | SimCommand::Pause
        | SimCommand::SetSpeed { .. }
        | SimCommand::JumpClock { .. }
        | SimCommand::Acknowledge { .. }
        | SimCommand::SetDelayMode { .. }
        | SimCommand::SetFailureMode { .. }
        | SimCommand::CheckRouteStart { .. }
        | SimCommand::SetRoute { .. }
        | SimCommand::SetAllAutoRoutes
        | SimCommand::CallOn { .. }
        | SimCommand::CancelRoute { .. }
        | SimCommand::TogglePoints { .. }
        | SimCommand::ToggleCrossing { .. }
        | SimCommand::SetTrainFailureRate { .. } => return None,
    };
    Some(outcome.unwrap_or_else(CommandResult::refused))
}

#[cfg(test)]
mod tests;
