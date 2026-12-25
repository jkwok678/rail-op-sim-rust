//! What the signaller does, in one place, so the panel and the keyboard cannot disagree.

use rail_sim::clock::{SpeedStep, step_speed};
use rail_sim::disruptions::DisruptionLevel;
use rail_sim::types::{RouteKind, SimCommand};

use super::{Follow, LockPrompt, Session, Then, WarningResume};
use crate::file_stamp::FileTime;
use crate::messages::{RequestId, ToEngine};
use crate::operate_input::OperateIntent;

impl Session {
    /// A command the signaller gave: the reply becomes the panel's notice.
    pub fn sim_command(&mut self, command: SimCommand) {
        self.send_command(command, Follow::Say(Then::Nothing));
    }

    /// why: leaves the panel's notice alone, for a command the signaller did not give themselves.
    pub fn quiet_sim_command(&mut self, command: SimCommand) {
        self.send_command(command, Follow::Quiet);
    }

    /// Asks for the session as it is now. `Effect::SnapshotReady` with the same
    /// id says `snapshot` holds it. `None` when the session cannot answer.
    pub fn refresh_snapshot(&mut self) -> Option<RequestId> {
        self.request(Follow::Snapshot, |id| ToEngine::RequestSnapshot { id })
    }

    fn clear_warning_hold(&mut self) {
        self.warning_resume_seq += 1;
        self.clock_held_by_warnings = false;
        self.warning_resume = WarningResume::None;
    }

    pub fn run_or_pause(&mut self) {
        // why: an explicit Run/Pause while hovering overrides the warning hold, so leaving the list does not undo it.
        self.clear_warning_hold();
        let command = if self.is_running() {
            SimCommand::Pause
        } else {
            SimCommand::Run
        };
        self.sim_command(command);
    }

    pub fn change_speed(&mut self, step: SpeedStep) {
        let speed = self.view.as_ref().map_or(1.0, |view| view.speed);
        self.sim_command(SimCommand::SetSpeed {
            speed: step_speed(speed, step),
        });
    }

    pub fn jump_clock(&mut self, minutes: f64) {
        self.sim_command(SimCommand::JumpClock { minutes });
    }

    pub fn set_delay_mode(&mut self, mode: DisruptionLevel) {
        self.sim_command(SimCommand::SetDelayMode { mode });
    }

    pub fn set_failure_mode(&mut self, mode: DisruptionLevel) {
        self.sim_command(SimCommand::SetFailureMode { mode });
    }

    pub fn set_train_failure_hours(&mut self, hours: f64) {
        self.sim_command(SimCommand::SetTrainFailureRate { hours });
    }

    pub fn choose_route_kind(&mut self, kind: RouteKind) {
        self.set_route_kind(kind);
    }

    /// why: a half-made route is dropped, because the clicks it was waiting for may now be on a route.
    pub fn set_all_auto_routes(&mut self) {
        self.send_command(
            SimCommand::SetAllAutoRoutes,
            Follow::Say(Then::ForgetRouteStart),
        );
    }

    pub fn toggle_route_cancel(&mut self) {
        self.set_cancel_armed(!self.cancel_armed);
    }

    /// Stops cancelling, as Escape does.
    pub fn disarm_route_cancel(&mut self) {
        self.set_cancel_armed(false);
    }

    /// Drops a half-made route, as Escape does.
    pub fn abandon_route(&mut self) {
        self.set_route_start(None);
    }

    pub fn toggle_call_on(&mut self) {
        let allowed = self
            .view
            .as_ref()
            .is_some_and(|view| view.trains.iter().any(|train| train.calling_on_allowed));
        if !self.call_on_armed && !allowed {
            return;
        }
        self.set_call_on_armed(!self.call_on_armed);
    }

    pub fn toggle_summary(&mut self) {
        self.show_summary = !self.show_summary;
    }

    pub fn toggle_log(&mut self) {
        self.show_log = !self.show_log;
    }

    pub fn toggle_actions_due(&mut self) {
        self.show_actions_due = !self.show_actions_due;
    }

    /// why: RailOS writes this file when operation stops. Here the signaller saves
    /// it from the panel, at any time. `at` goes into the file's name.
    pub fn save_performance_log(&mut self, at: FileTime) {
        if self.view.is_some() {
            self.request(Follow::SaveLog(at), |id| ToEngine::RequestLog { id });
        }
    }

    pub fn apply_operate_intent(&mut self, intent: OperateIntent) {
        if let OperateIntent::OpenTrainMenu {
            train_id,
            screen_x,
            screen_y,
        } = intent
        {
            self.open_train_menu(train_id, screen_x, screen_y);
            return;
        }
        self.close_train_menu();
        match intent {
            OperateIntent::None | OperateIntent::OpenTrainMenu { .. } => {}
            OperateIntent::AbandonRoute => {
                self.set_route_start(None);
                self.notice = None;
            }
            OperateIntent::StartRoute { at, kind } => self.send_command(
                SimCommand::CheckRouteStart { at, kind },
                Follow::Say(Then::RememberRouteStart(at)),
            ),
            // why: a refused end leaves the start in place, so another end can be tried.
            OperateIntent::FinishRoute {
                from,
                to,
                via,
                kind,
            } => self.send_command(
                SimCommand::SetRoute {
                    from,
                    to,
                    kind,
                    via,
                },
                Follow::Say(Then::ForgetRouteStart),
            ),
            OperateIntent::AddVia { at } => self.route_via.push(at),
            OperateIntent::CancelRoute { at } => self.send_command(
                SimCommand::CancelRoute { at, lock: false },
                Follow::Say(Then::OfferLock(at)),
            ),
            OperateIntent::CallOn { at } => {
                self.set_call_on_armed(false);
                self.sim_command(SimCommand::CallOn { at });
            }
            OperateIntent::TogglePoints { at } => {
                self.sim_command(SimCommand::TogglePoints { at });
            }
            OperateIntent::ToggleCrossing { at } => {
                self.sim_command(SimCommand::ToggleCrossing { at });
            }
        }
    }

    /// why: sent without waiting for the answer before it, so it cannot start the clock of a session opened since.
    fn restart_clock(&mut self, prompt: LockPrompt) {
        if prompt.clock_was_running {
            self.quiet_sim_command(SimCommand::Run);
        }
    }

    /// why: sends the same cancel again with a lock. The clock may have run on for
    /// a moment before it stopped, so the engine decides afresh: an ordinary cancel
    /// or a refusal is as right as a lock.
    pub fn lock_route(&mut self) {
        let Some(prompt) = self.lock_prompt.take() else {
            return;
        };
        self.sim_command(SimCommand::CancelRoute {
            at: prompt.at,
            lock: true,
        });
        self.restart_clock(prompt);
    }

    pub fn keep_route(&mut self) {
        if let Some(prompt) = self.lock_prompt.take() {
            self.restart_clock(prompt);
        }
    }

    /// why: RailOS stops the clock while the pointer is over a warning (InterfaceUnit.cpp:10633).
    /// Only a clock this started is started again, so a pause the player chose stays.
    pub fn hold_clock_for_warnings(&mut self, hold: bool) {
        if hold {
            let running_or_resuming =
                self.is_running() || self.warning_resume != WarningResume::None;
            if self.clock_held_by_warnings || !running_or_resuming {
                return;
            }
            self.warning_resume_seq += 1;
            self.warning_resume = WarningResume::None;
            self.clock_held_by_warnings = true;
            self.quiet_sim_command(SimCommand::Pause);
            return;
        }
        if !self.clock_held_by_warnings {
            return;
        }
        self.clock_held_by_warnings = false;
        self.warning_resume_seq += 1;
        self.warning_resume = WarningResume::Sent;
        // why: sent whatever the view says, as the pointer can leave before the view has caught up with the pause. A clock already running refuses it.
        self.send_command(
            SimCommand::Run,
            Follow::ResumeClock(self.warning_resume_seq),
        );
    }
}
