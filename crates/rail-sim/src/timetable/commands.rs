//! What a train does where it stands: turning round, changing its description or top speed, and ending its day.

use rail_core::numbers;
use rail_core::timetable::{Action, ActionKind, action_time};

use super::places::{reverse, standing_at};
use super::shuttles::{NewService, become_service};
use super::working::{action_due, first_report};
use crate::context::RunnerContext;
use crate::reminders::mark_of;
use crate::types::{TrainId, TrainStatus};

pub(super) fn remain_here(ctx: &mut RunnerContext<'_>, id: TrainId, warned: bool) {
    let train = &mut ctx.state.trains[id];
    if train.working.done {
        return;
    }
    let mark = mark_of(train, warned, false);
    train.working.done = true;
    train.status = TrainStatus::Finished;
    let at = standing_at(ctx.graph, train);
    let text = format!("{} terminated at {at}", train.headcode);
    ctx.info(text, mark);
}

pub(super) fn hold_unsupported(ctx: &mut RunnerContext<'_>, train: TrainId, kind: ActionKind) {
    if !first_report(ctx, train) {
        return;
    }
    let text = format!(
        "{} is held: \"{}\" is not supported by the simulator yet.",
        ctx.state.trains[train].headcode,
        kind.as_str(),
    );
    ctx.log.warning(ctx.state.time, text);
}

pub(super) fn run_command(ctx: &mut RunnerContext<'_>, id: TrainId, action: &Action) -> bool {
    if !action_time(action).is_some_and(|time| action_due(ctx, id, time)) {
        return false;
    }
    let at = standing_at(ctx.graph, &ctx.state.trains[id]);
    let done = match action {
        Action::ChangeDirection(_) => {
            reverse(ctx, id);
            format!("changed direction at {at}")
        }
        Action::ChangeDescription(a) => {
            let train = &mut ctx.state.trains[id];
            train.description.clone_from(&a.description);
            format!("changed its description to '{}' at {at}", a.description)
        }
        Action::ChangeMaxSpeed(a) => {
            ctx.state.trains[id].max_speed = a.max_speed_kmh / 3.6;
            let speed = numbers::to_text(a.max_speed_kmh);
            format!("changed its maximum speed to {speed} km/h at {at}")
        }
        Action::FinishNewService(a) => {
            let next = NewService {
                service: &a.next_ref,
                at: &at,
                message: None,
                repeat: None,
                warned: a.warning == Some(true),
                take_reminder: true,
            };
            return become_service(ctx, id, next);
        }
        _ => return false,
    };
    let now = ctx.state.time;
    let train = &mut ctx.state.trains[id];
    let mark = mark_of(train, action.warning(), false);
    let text = format!("{} {done}", train.headcode);
    train.working.index += 1;
    train.working.last_action_at = now;
    train.working.release_at = None;
    ctx.info(text, mark);
    true
}
