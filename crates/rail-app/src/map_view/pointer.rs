//! What the mouse does on the map: panning, clicks and what is under the pointer.

use gpui_kit::{Context, EventEmitter, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
use gpui_kit::{Pixels, Point, Window};
use rail_core::{timetable::Cell, track::TrackKind};
use rail_session::operate_input::{ClickButton, OperateClick};
use rail_sim::{types::TrainId, view_types::SimView};

use super::MapView;
use crate::camera::vec2;

/// why: a hand is never quite still, so a press is a click until it has gone further than this.
const DRAG_THRESHOLD: f32 = 3.0;

/// What is under the pointer, for a tooltip.
#[derive(Clone, Copy, Debug)]
pub struct Hover {
    pub cell: Cell,
    /// Where the pointer was in the window when this came under it.
    pub position: Point<Pixels>,
    pub train: Option<TrainId>,
    pub exit: bool,
    pub failure: bool,
    pub track: bool,
}

/// why: the pointer moving about over the same things is no news.
impl PartialEq for Hover {
    fn eq(&self, other: &Self) -> bool {
        (self.cell, self.train, self.exit, self.failure, self.track)
            == (
                other.cell,
                other.train,
                other.exit,
                other.failure,
                other.track,
            )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapEvent {
    /// A press that did not pan, and where in the window it was let go.
    Clicked(OperateClick, Point<Pixels>),
    Hovered(Option<Hover>),
}

impl EventEmitter<MapEvent> for MapView {}

#[derive(Clone, Copy)]
pub(super) struct Press {
    button: MouseButton,
    from: Point<Pixels>,
    last: Point<Pixels>,
    pub(super) panning: bool,
}

fn is_drag(from: Point<Pixels>, to: Point<Pixels>) -> bool {
    let moved = to - from;
    f32::from(moved.x).abs() > DRAG_THRESHOLD || f32::from(moved.y).abs() > DRAG_THRESHOLD
}

impl MapView {
    pub(super) fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.press.is_some() {
            return;
        }
        // why: the middle button does nothing but pan.
        let panning = event.button == MouseButton::Middle;
        self.press = Some(Press {
            button: event.button,
            from: event.position,
            last: event.position,
            panning,
        });
        if panning {
            cx.notify();
        }
    }

    pub(super) fn drag_to(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(mut press) = self.press else {
            return;
        };
        // why: a button let go outside the window sends no release here.
        if event.pressed_button.is_none() {
            self.abandon_press(cx);
            return;
        }
        if !press.panning
            && press.button == MouseButton::Left
            && is_drag(press.from, event.position)
        {
            press.panning = true;
            self.hovered(None, cx);
            cx.notify();
        }
        if press.panning {
            let delta = event.position - press.last;
            press.last = event.position;
            let delta = vec2(f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
            self.change(|camera, _| camera.pan_by(delta), cx);
        }
        self.press = Some(press);
    }

    fn abandon_press(&mut self, cx: &mut Context<Self>) {
        if self.press.take().is_some_and(|press| press.panning) {
            cx.notify();
        }
    }

    pub(super) fn release(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(press) = self.press.filter(|press| press.button == event.button) else {
            return;
        };
        self.abandon_press(cx);
        if press.panning
            || is_drag(press.from, event.position)
            || !self.bounds.contains(&event.position)
        {
            return;
        }
        let button = match press.button {
            MouseButton::Left => ClickButton::Left,
            MouseButton::Right => ClickButton::Right,
            MouseButton::Middle | MouseButton::Navigate(_) => return,
        };
        let click = self.click_at(button, event.position);
        cx.emit(MapEvent::Clicked(click, event.position));
    }

    fn cell_under(&self, position: Point<Pixels>) -> Cell {
        let (gx, gy) = self.camera.cell_at(self.local(position));
        Cell { gx, gy }
    }

    fn click_at(&self, button: ClickButton, position: Point<Pixels>) -> OperateClick {
        let cell = self.cell_under(position);
        let track = self.scene.tracks.get(&(cell.gx, cell.gy));
        OperateClick {
            button,
            cell,
            on_points: track.is_some_and(|t| t.kind == TrackKind::Switch),
            on_crossing: track.is_some_and(|t| t.level_crossing),
            on_track: track.is_some(),
            ends_route: track.is_some_and(|t| {
                matches!(
                    t.kind,
                    TrackKind::Signal | TrackKind::Buffer | TrackKind::Exit
                )
            }),
            train_id: train_at(self.view(), cell),
            screen_x: f32::from(position.x),
            screen_y: f32::from(position.y),
        }
    }

    fn hover_at(&self, position: Point<Pixels>) -> Option<Hover> {
        let cell = self.cell_under(position);
        let track = self.scene.tracks.get(&(cell.gx, cell.gy));
        let view = self.view();
        let train = train_at(view, cell);
        let exit = view.is_some() && track.is_some_and(|t| t.kind == TrackKind::Exit);
        let failure = view.is_some_and(|view| {
            view.failures
                .iter()
                .any(|f| (f.gx, f.gy) == (cell.gx, cell.gy))
        });
        let hover = Hover {
            cell,
            position,
            train,
            exit,
            failure,
            track: track.is_some(),
        };
        (hover.track || train.is_some() || failure).then_some(hover)
    }

    pub(super) fn point_at(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer = Some(event.position);
        if !self.press.is_some_and(|press| press.panning) {
            let hover = self.hover_at(event.position);
            self.hovered(hover, cx);
        }
    }

    pub(super) fn pointer_left(&mut self, inside: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if !inside {
            self.pointer = None;
            self.hovered(None, cx);
        }
    }

    /// why: a train can come to a pointer that has not moved.
    pub(super) fn rehover(&mut self, cx: &mut Context<Self>) {
        if let Some(position) = self.pointer {
            let hover = self.hover_at(position);
            self.hovered(hover, cx);
        }
    }

    fn hovered(&mut self, hover: Option<Hover>, cx: &mut Context<Self>) {
        if self.hover != hover {
            self.hover = hover;
            cx.emit(MapEvent::Hovered(hover));
        }
    }
}

/// The first train with any length in this cell.
fn train_at(view: Option<&SimView>, cell: Cell) -> Option<TrainId> {
    view?
        .trains
        .iter()
        .find(|train| {
            train
                .segs
                .iter()
                .any(|s| (s.gx, s.gy) == (cell.gx, cell.gy) && s.to > s.from)
        })
        .map(|train| train.id)
}
