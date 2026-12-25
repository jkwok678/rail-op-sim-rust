//! What the mouse does on the map: panning, clicks and what is under the pointer.

use gpui_kit::{Context, EventEmitter, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
use gpui_kit::{Pixels, Point, Window};
use rail_core::{timetable::Cell, track::TrackKind};
use rail_editor::pointer::{Button, Release};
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
    mouse: MouseButton,
    pub(super) from: Point<Pixels>,
    last: Point<Pixels>,
    pub(super) panning: bool,
    /// The editor's tool has this press.
    pub(super) editing: bool,
}

impl Press {
    pub(super) fn button(&self) -> Button {
        match self.mouse {
            MouseButton::Right => Button::Secondary,
            MouseButton::Left | MouseButton::Middle | MouseButton::Navigate(_) => Button::Primary,
        }
    }
}

pub(super) fn is_drag(from: Point<Pixels>, to: Point<Pixels>) -> bool {
    let moved = to - from;
    f32::from(moved.x).abs() > DRAG_THRESHOLD || f32::from(moved.y).abs() > DRAG_THRESHOLD
}

impl MapView {
    pub(super) fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(press) = self.press {
            // why: the middle button takes the map from the tool, as the press became a pan.
            if !(press.editing && event.button == MouseButton::Middle) {
                return;
            }
            self.abandon_press(cx);
        }
        let editable = self.editable(cx);
        // why: the middle button does nothing but pan, and so does the left while Space is held.
        let panning = event.button == MouseButton::Middle
            || (self.space && editable && event.button == MouseButton::Left);
        let editing =
            editable && !panning && matches!(event.button, MouseButton::Left | MouseButton::Right);
        let press = Press {
            mouse: event.button,
            from: event.position,
            last: event.position,
            panning,
            editing,
        };
        self.press = Some(press);
        if panning {
            cx.notify();
        }
        if editing {
            self.tell_down(press.button(), event.position, cx);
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
        if press.editing {
            // why: as in a browser, a tool hears nothing of a pointer that is off the map.
            if self.bounds.contains(&event.position) && self.tell_move(event.position, cx) {
                self.hovered(None, cx);
            }
            return;
        }
        // why: while editing, a bare left drag belongs to the tools.
        if !press.panning && press.mouse == MouseButton::Left && is_drag(press.from, event.position)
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
        let Some(press) = self.press else {
            return;
        };
        if press.editing {
            self.tell_up(press.button(), press.last, Release::Cancelled, cx);
        }
        self.press = None;
        if press.panning {
            cx.notify();
        }
    }

    pub(super) fn release(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(press) = self.press.filter(|press| press.mouse == event.button) else {
            return;
        };
        if press.editing {
            let how = if !self.bounds.contains(&event.position) {
                Release::Cancelled
            } else if is_drag(press.from, event.position) {
                Release::Drag
            } else {
                Release::Click
            };
            self.tell_up(press.button(), event.position, how, cx);
            self.press = None;
            return;
        }
        self.abandon_press(cx);
        if press.panning
            || is_drag(press.from, event.position)
            || !self.bounds.contains(&event.position)
        {
            return;
        }
        let button = match press.mouse {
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
        // why: a press is followed by the window's listener, wherever it goes.
        if self
            .press
            .is_some_and(|press| press.panning || press.editing)
        {
            return;
        }
        let hover = self.hover_at(event.position);
        self.hovered(hover, cx);
        if self.editable(cx) && self.press.is_none() {
            self.tell_move(event.position, cx);
        }
    }

    pub(super) fn pointer_left(&mut self, inside: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if !inside {
            self.pointer = None;
            self.hovered(None, cx);
            self.tell_left(cx);
        }
    }

    /// why: a train can come to a pointer that has not moved.
    pub(super) fn rehover(&mut self, cx: &mut Context<Self>) {
        if let Some(position) = self.pointer {
            let hover = self.hover_at(position);
            self.hovered(hover, cx);
        }
    }

    pub(super) fn hovered(&mut self, hover: Option<Hover>, cx: &mut Context<Self>) {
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
