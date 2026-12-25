//! What a click on the map asks for.

use rail_core::timetable::Cell;
use rail_sim::types::{RouteKind, TrainId};

/// why: pure, so the click rules test as a table without the panel or the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperateInputState<'a> {
    pub route_kind: RouteKind,
    pub cancel_armed: bool,
    pub call_on_armed: bool,
    pub route_start: Option<Cell>,
    /// why: tracks pinned since the start was chosen, so the route goes the way the signaller means.
    pub route_via: &'a [Cell],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickButton {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OperateClick {
    pub button: ClickButton,
    pub cell: Cell,
    pub on_points: bool,
    /// why: a route cannot start on a level crossing, so a click there is free to lower or raise it.
    pub on_crossing: bool,
    /// why: a click on track that cannot end a route pins it as a via point instead.
    pub on_track: bool,
    /// why: signals, buffers and exits are where a route ends.
    pub ends_route: bool,
    pub train_id: Option<TrainId>,
    pub screen_x: f32,
    pub screen_y: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OperateIntent {
    None,
    StartRoute {
        at: Cell,
        kind: RouteKind,
    },
    FinishRoute {
        from: Cell,
        to: Cell,
        via: Vec<Cell>,
        kind: RouteKind,
    },
    AddVia {
        at: Cell,
    },
    AbandonRoute,
    CancelRoute {
        at: Cell,
    },
    CallOn {
        at: Cell,
    },
    TogglePoints {
        at: Cell,
    },
    ToggleCrossing {
        at: Cell,
    },
    OpenTrainMenu {
        train_id: TrainId,
        screen_x: f32,
        screen_y: f32,
    },
}

pub fn resolve_operate_click(state: &OperateInputState<'_>, click: &OperateClick) -> OperateIntent {
    let at = click.cell;
    if click.button == ClickButton::Right {
        if state.cancel_armed {
            return OperateIntent::CancelRoute { at };
        }
        if state.route_start.is_some() {
            return OperateIntent::AbandonRoute;
        }
        return match click.train_id {
            Some(train_id) => OperateIntent::OpenTrainMenu {
                train_id,
                screen_x: click.screen_x,
                screen_y: click.screen_y,
            },
            None => OperateIntent::None,
        };
    }
    if state.cancel_armed {
        return OperateIntent::None;
    }
    if state.call_on_armed {
        return OperateIntent::CallOn { at };
    }
    if let Some(from) = state.route_start {
        return route_click(state, from, click);
    }
    if click.on_points {
        return OperateIntent::TogglePoints { at };
    }
    if click.on_crossing {
        return OperateIntent::ToggleCrossing { at };
    }
    OperateIntent::StartRoute {
        at,
        kind: state.route_kind,
    }
}

/// why: clicking the last via point again ends the route there, so an
/// unrestricted route can still end on plain track.
fn route_click(state: &OperateInputState<'_>, from: Cell, click: &OperateClick) -> OperateIntent {
    let cell = click.cell;
    if from == cell {
        return OperateIntent::AbandonRoute;
    }
    let finish = |via: &[Cell]| OperateIntent::FinishRoute {
        from,
        to: cell,
        via: via.to_vec(),
        kind: state.route_kind,
    };
    if let Some((&last, earlier)) = state.route_via.split_last()
        && last == cell
    {
        return finish(earlier);
    }
    if click.ends_route {
        return finish(state.route_via);
    }
    if !click.on_track || state.route_via.contains(&cell) {
        return OperateIntent::None;
    }
    OperateIntent::AddVia { at: cell }
}

#[cfg(test)]
mod tests;
