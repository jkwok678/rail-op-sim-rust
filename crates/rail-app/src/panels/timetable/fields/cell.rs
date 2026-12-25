//! The boxes and pick button for a cell of the map.

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, InputState},
    },
    prelude::*,
    *,
};
use rail_core::{js, timetable::Cell};

use super::{FieldEvent, boxed, column, flagged, input_of, label_line, set_text};
use crate::panels::builder::value_fields::number;

/// The player pressed the pick button of a [`CellField`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickPressed;

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

/// A whole number that fits a cell, as a browser reads it. A blank is 0.
fn coordinate(text: &str) -> Option<i32> {
    let n = number(text)?;
    (n.fract() == 0.0 && n >= f64::from(i32::MIN) && n <= f64::from(i32::MAX)).then_some(n as i32)
}

/// A labelled pair of boxes for a cell, with the id `id`. The boxes are in `{id}-x`
/// and `{id}-y`, and the button that asks to pick on the map is `{id}-pick`.
pub struct CellField {
    id: SharedString,
    label: SharedString,
    x: Entity<InputState>,
    y: Entity<InputState>,
    value: Option<Cell>,
    picking: bool,
    _typed: [Subscription; 2],
}

impl EventEmitter<FieldEvent<Cell>> for CellField {}
impl EventEmitter<PickPressed> for CellField {}

impl CellField {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let x = cx.new(|cx| InputState::new(window, cx));
        let y = cx.new(|cx| InputState::new(window, cx));
        let typed = [(&x, Axis::X), (&y, Axis::Y)].map(|(input, axis)| {
            cx.subscribe_in(input, window, move |this, input, event, window, cx| {
                this.on_input(input, axis, event, window, cx);
            })
        });
        Self {
            id: id.into(),
            label: label.into(),
            x,
            y,
            value: None,
            picking: false,
            _typed: typed,
        }
    }

    /// What is in the two boxes, as typed.
    pub fn text(&self, cx: &App) -> (SharedString, SharedString) {
        (self.x.read(cx).value(), self.y.read(cx).value())
    }

    /// Follows the timetable, and whether this cell is being picked on the map.
    pub fn sync(
        &mut self,
        value: Cell,
        picking: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking != picking {
            self.picking = picking;
            cx.notify();
        }
        if self.value == Some(value) {
            return;
        }
        self.value = Some(value);
        for (input, wanted) in [(&self.x, value.gx), (&self.y, value.gy)] {
            let text = input.read(cx).value();
            if js::trim(&text).is_empty() || coordinate(&text) != Some(wanted) {
                set_text(input, wanted.to_string(), window, cx);
            }
        }
        cx.notify();
    }

    fn on_input(
        &mut self,
        input: &Entity<InputState>,
        axis: Axis,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let text = input.read(cx).value();
                if let (Some(n), Some(mut cell)) = (coordinate(&text), self.value) {
                    // why: a cleared box is a 0 in the web app, and shows it.
                    if js::trim(&text).is_empty() {
                        set_text(input, n.to_string(), window, cx);
                    }
                    match axis {
                        Axis::X => cell.gx = n,
                        Axis::Y => cell.gy = n,
                    }
                    cx.emit(FieldEvent::Commit(cell));
                }
                cx.notify();
            }
            InputEvent::Blur => cx.emit(FieldEvent::<Cell>::Blur),
            InputEvent::Focus | InputEvent::PressEnter { .. } => {}
        }
    }

    fn part(&self, input: &Entity<InputState>, axis: &str, cx: &App) -> impl IntoElement {
        let text = input.read(cx).value();
        let invalid = coordinate(&text).is_none();
        let name = SharedString::from(format!("{} {axis}", self.label));
        let id = SharedString::from(format!("{}-{axis}", self.id));
        div().flex_1().min_w_0().child(
            boxed(id, flagged(&name, invalid), input)
                .child(input_of(input, name, invalid, cx))
                .test_support(),
        )
    }
}

impl Render for CellField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, tooltip) = if self.picking {
            (
                format!("Click the map to set {}", self.label),
                "Click the map, or press Escape",
            )
        } else {
            (format!("Pick {} on the map", self.label), "Pick on the map")
        };
        let button = Button::new(SharedString::from(format!("{}-pick", self.id)))
            .small()
            .size(px(32.))
            .flex_none()
            .rounded_none()
            .icon(Lucide::Crosshair)
            .accessibility_label(name)
            .tooltip(tooltip)
            .selected(self.picking)
            .toggled(self.picking)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PickPressed)));
        let button = if self.picking {
            button.primary()
        } else {
            button.outline()
        };
        column(self.id.clone(), self.label.clone())
            .child(label_line(self.label.clone(), cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.part(&self.x, "x", cx))
                    .child(self.part(&self.y, "y", cx))
                    .child(button),
            )
            .test_support()
    }
}
