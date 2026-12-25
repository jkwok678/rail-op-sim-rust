use rail_sim::types::{RouteKind, RunState, TrainStatus, WaitReason};
use rail_sim::view_types::{SimView, TrainView};

use super::*;
use crate::test_fixtures::{sim_view, train_view};

const READY: SessionStatus = SessionStatus::Ready;

fn running() -> SimView {
    SimView {
        run: RunState::Running,
        ..sim_view()
    }
}

fn idle_state() -> RouteState {
    RouteState {
        route_kind: RouteKind::Preferred,
        cancel_armed: false,
        call_on_armed: false,
        route_started: false,
    }
}

#[test]
fn shows_dashes_before_the_first_view() {
    let controls = clock_controls(None, SessionStatus::Loading);
    assert_eq!(
        (controls.time.as_str(), controls.speed.as_str()),
        ("--:--:--", "×1")
    );
    assert!(!controls.enabled);
    let controls = clock_controls(Some(&running()), READY);
    assert_eq!(
        (controls.time.as_str(), controls.run_label),
        ("06:00:00", "Pause")
    );
}

#[test]
fn offers_a_jump_only_while_the_clock_is_not_running() {
    assert!(jump_shown(Some(&sim_view()), READY));
    assert!(!jump_shown(Some(&running()), READY));
    assert!(!jump_shown(Some(&sim_view()), SessionStatus::Error));
    assert_eq!(jump_preview(Some(&sim_view()), 0), None);
    assert_eq!(
        jump_preview(Some(&sim_view()), 71).as_deref(),
        Some("New time 07:11:00")
    );
}

#[test]
fn holds_the_route_actions_while_paused() {
    let paused = SimView {
        run: RunState::Paused,
        ..sim_view()
    };
    let controls = route_controls(Some(&paused), READY, idle_state());
    assert!(controls.kinds_enabled);
    assert!(!controls.set_all_enabled);
    assert!(route_controls(Some(&sim_view()), READY, idle_state()).set_all_enabled);
    assert!(!route_controls(None, READY, idle_state()).set_all_enabled);
}

#[test]
fn shows_no_kind_as_chosen_while_cancelling_or_calling_on() {
    let view = SimView {
        trains: vec![TrainView {
            calling_on_allowed: true,
            ..train_view()
        }],
        ..running()
    };
    let armed = RouteState {
        call_on_armed: true,
        ..idle_state()
    };
    let controls = route_controls(Some(&view), READY, armed);
    assert_eq!(controls.active_kind, None);
    assert!(controls.call_on_enabled && controls.call_on_pressed);
    assert_eq!(
        controls.hint,
        "Click the stop signal to call the waiting train on."
    );
    let plain = route_controls(Some(&running()), READY, idle_state());
    assert_eq!(plain.active_kind, Some(RouteKind::Preferred));
    assert!(!plain.call_on_enabled);
}

#[test]
fn lists_trains_in_the_views_order() {
    let train = TrainView {
        description: "Stopper".to_owned(),
        reminder: Some("Hold".to_owned()),
        status: TrainStatus::Waiting,
        wait: Some(WaitReason::Signal),
        ..train_view()
    };
    let view = SimView {
        trains: vec![train],
        ..running()
    };
    let TrainList::Rows(rows) = train_list(Some(&view), READY, None) else {
        unreachable!("there is a train")
    };
    let row = rows
        .first()
        .cloned()
        .map(|row| (row.status, row.attention, row.note, row.title));
    assert_eq!(
        row,
        Some((
            "At signal".to_owned(),
            true,
            Some("Note: Hold".to_owned()),
            Some("Stopper · Hold".to_owned())
        ))
    );
}

#[test]
fn says_why_there_are_no_trains() {
    assert_eq!(
        train_list(None, SessionStatus::Loading, None),
        TrainList::Starting
    );
    assert_eq!(
        train_list(None, SessionStatus::Error, Some("boom")),
        TrainList::Error("boom".to_owned())
    );
    assert_eq!(
        train_list(Some(&running()), READY, None),
        TrainList::Empty("No trains on the railway yet.")
    );
}
