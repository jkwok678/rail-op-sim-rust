use super::*;

const AT: Cell = Cell { gx: 3, gy: 1 };
const START: Cell = Cell { gx: 1, gy: 1 };
const VIA1: Cell = Cell { gx: 4, gy: 2 };
const VIA2: Cell = Cell { gx: 5, gy: 2 };

const IDLE: OperateInputState<'static> = OperateInputState {
    route_kind: RouteKind::Preferred,
    cancel_armed: false,
    call_on_armed: false,
    route_start: None,
    route_via: &[],
};

const STARTED: OperateInputState<'static> = OperateInputState {
    route_start: Some(START),
    ..IDLE
};

const CANCELLING: OperateInputState<'static> = OperateInputState {
    cancel_armed: true,
    ..IDLE
};

fn click(button: ClickButton, cell: Cell) -> OperateClick {
    OperateClick {
        button,
        cell,
        on_points: false,
        on_crossing: false,
        on_track: true,
        ends_route: false,
        train_id: None,
        screen_x: 0.0,
        screen_y: 0.0,
    }
}

fn finish(to: Cell, via: &[Cell]) -> OperateIntent {
    OperateIntent::FinishRoute {
        from: START,
        to,
        via: via.to_vec(),
        kind: RouteKind::Preferred,
    }
}

#[test]
fn resolves_clicks() {
    use ClickButton::{Left, Right};
    let start_here = OperateInputState {
        route_start: Some(AT),
        ..IDLE
    };
    let start_route = OperateIntent::StartRoute {
        at: AT,
        kind: RouteKind::Preferred,
    };
    let cases = [
        ("left, idle", IDLE, Left, false, start_route),
        (
            "left on points, idle",
            IDLE,
            Left,
            true,
            OperateIntent::TogglePoints { at: AT },
        ),
        (
            "left on a signal with a route started",
            STARTED,
            Left,
            false,
            finish(AT, &[]),
        ),
        (
            "left on points with a route started",
            STARTED,
            Left,
            true,
            OperateIntent::AddVia { at: AT },
        ),
        (
            "left on the start again",
            start_here,
            Left,
            false,
            OperateIntent::AbandonRoute,
        ),
        (
            "right with a route started",
            STARTED,
            Right,
            false,
            OperateIntent::AbandonRoute,
        ),
        ("right, idle", IDLE, Right, false, OperateIntent::None),
        (
            "right with cancel armed",
            CANCELLING,
            Right,
            false,
            OperateIntent::CancelRoute { at: AT },
        ),
        (
            "left with cancel armed",
            CANCELLING,
            Left,
            false,
            OperateIntent::CancelRoute { at: AT },
        ),
    ];
    for (name, state, button, on_points, expected) in cases {
        let click = OperateClick {
            on_points,
            ends_route: !on_points,
            ..click(button, AT)
        };
        assert_eq!(resolve_operate_click(&state, &click), expected, "{name}");
    }
}

#[test]
fn a_crossing_is_lowered_or_raised_only_when_nothing_else_is_asked() {
    let on_crossing = |state, button| {
        let click = OperateClick {
            on_crossing: true,
            ..click(button, AT)
        };
        resolve_operate_click(&state, &click)
    };
    let calling = OperateInputState {
        call_on_armed: true,
        ..IDLE
    };
    assert_eq!(
        on_crossing(IDLE, ClickButton::Left),
        OperateIntent::ToggleCrossing { at: AT }
    );
    assert_eq!(
        on_crossing(STARTED, ClickButton::Left),
        OperateIntent::AddVia { at: AT }
    );
    assert_eq!(
        on_crossing(calling, ClickButton::Left),
        OperateIntent::CallOn { at: AT }
    );
    assert_eq!(
        on_crossing(CANCELLING, ClickButton::Left),
        OperateIntent::CancelRoute { at: AT }
    );
    assert_eq!(
        on_crossing(CANCELLING, ClickButton::Right),
        OperateIntent::CancelRoute { at: AT }
    );
    assert_eq!(on_crossing(IDLE, ClickButton::Right), OperateIntent::None);
}

#[test]
fn a_right_click_on_a_train_opens_its_menu_after_cancel_and_route() {
    let on_train = |state| {
        let click = OperateClick {
            train_id: Some(TrainId(7)),
            screen_x: 100.0,
            screen_y: 200.0,
            ..click(ClickButton::Right, AT)
        };
        resolve_operate_click(&state, &click)
    };
    assert_eq!(
        on_train(IDLE),
        OperateIntent::OpenTrainMenu {
            train_id: TrainId(7),
            screen_x: 100.0,
            screen_y: 200.0,
        }
    );
    assert_eq!(on_train(CANCELLING), OperateIntent::CancelRoute { at: AT });
    assert_eq!(on_train(STARTED), OperateIntent::AbandonRoute);
}

#[test]
fn a_started_route_is_pinned_and_finished() {
    let via = [VIA1];
    let state = OperateInputState {
        route_via: &via,
        ..STARTED
    };
    let left = |state: &OperateInputState<'_>, cell, ends_route, on_track| {
        let click = OperateClick {
            ends_route,
            on_track,
            ..click(ClickButton::Left, cell)
        };
        resolve_operate_click(state, &click)
    };
    // plain track is the next via point
    assert_eq!(
        left(&state, VIA2, false, true),
        OperateIntent::AddVia { at: VIA2 }
    );
    // a signal, buffers or exit ends the route through the via points
    assert_eq!(left(&state, AT, true, true), finish(AT, &[VIA1]));
    // the last via point clicked again ends it there
    assert_eq!(left(&state, VIA1, false, true), finish(VIA1, &[]));
    // an earlier via point and empty ground are ignored
    let twice = [VIA1, VIA2];
    let twice = OperateInputState {
        route_via: &twice,
        ..STARTED
    };
    assert_eq!(left(&twice, VIA1, false, true), OperateIntent::None);
    let ground = Cell { gx: 9, gy: 9 };
    assert_eq!(left(&state, ground, false, false), OperateIntent::None);
}
