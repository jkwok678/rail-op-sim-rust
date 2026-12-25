//! The labelled fields the timetable editor's forms are made of.
//!
//! Each field is an entity. A form makes it once with `new`, calls `sync` with
//! what the timetable holds whenever that may have changed (calling it again with
//! the same thing does nothing), and subscribes to its [`FieldEvent`]s:
//!
//! ```ignore
//! let field = cx.new(|cx| TimeField::new("day-starts", "Day starts", window, cx));
//! cx.subscribe_in(&field, window, |this, _, event: &FieldEvent<SimTime>, window, cx| {
//!     match event {
//!         FieldEvent::Commit(time) => { /* write it to the timetable */ }
//!         FieldEvent::Blur => { /* end_field_edit */ }
//!     }
//! });
//! field.update(cx, |field, cx| field.sync(start_time, window, cx));
//! ```
//!
//! `sync` never commits. A field fills the width its parent gives it. A box keeps
//! half-typed text while what is synced stays the same, so a form that moves on to
//! edit another thing makes new fields for it.

mod cell;
mod choice;
mod text;

use std::marker::PhantomData;

use gpui_kit::{
    component::{
        ActiveTheme as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};
use rail_core::{
    js,
    timetable::{SimTime, format_sim_time, try_parse_sim_time},
};

pub use self::{
    cell::{CellField, PickPressed},
    choice::{CheckField, ChoiceField},
    text::{HeadcodeField, TextField},
};
use crate::panels::builder::value_fields::number;

/// What a field says to the form that holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldEvent<T> {
    /// The player entered this.
    Commit(T),
    /// The player has left the field, so the next edit is a step of its own.
    Blur,
}

/// What sets one [`ValueField`] apart from another.
pub trait BoxKind: 'static {
    type Value: Copy + PartialEq;
    const PLACEHOLDER: &'static str = "";
    /// Whether text that is refused is flagged.
    const FLAGGED: bool;
    /// Whether leaving the box writes its value out in full.
    const TIDIED: bool = false;
    /// `None` for text that is not to be committed.
    fn read(text: &str) -> Option<Self::Value>;
    fn show(value: Self::Value) -> String;
}

pub struct Time;
pub struct Number;
pub struct Whole;

impl BoxKind for Time {
    type Value = SimTime;
    const PLACEHOLDER: &'static str = "HH:MM";
    const FLAGGED: bool = true;
    const TIDIED: bool = true;

    fn read(text: &str) -> Option<SimTime> {
        try_parse_sim_time(text)
    }

    fn show(value: SimTime) -> String {
        format_sim_time(value, false)
    }
}

/// why: a cleared box is not committed, so it does not become a zero the user did not type.
fn typed_number(text: &str) -> Option<f64> {
    if js::trim(text).is_empty() {
        return None;
    }
    number(text).filter(|n| n.is_finite())
}

impl BoxKind for Number {
    type Value = f64;
    const FLAGGED: bool = false;

    fn read(text: &str) -> Option<f64> {
        typed_number(text)
    }

    fn show(value: f64) -> String {
        js::number_to_string(value)
    }
}

impl BoxKind for Whole {
    type Value = i64;
    const FLAGGED: bool = true;

    fn read(text: &str) -> Option<i64> {
        const SAFE: f64 = 9_007_199_254_740_991.0;
        typed_number(text)
            .filter(|n| n.fract() == 0.0 && n.abs() <= SAFE)
            .map(|n| n as i64)
    }

    fn show(value: i64) -> String {
        value.to_string()
    }
}

/// A box for a time of day. Half-typed text stays, flagged, and is not committed.
pub type TimeField = ValueField<Time>;
/// A box for a number. A cleared box or a bad number is not committed.
pub type NumberField = ValueField<Number>;
/// A [`NumberField`] for a count: a fraction is flagged and not committed.
pub type WholeNumberField = ValueField<Whole>;

/// A labelled box whose text stands for one value, with the id `id`.
pub struct ValueField<K: BoxKind> {
    id: SharedString,
    label: SharedString,
    input: Entity<InputState>,
    /// The text of what was last synced.
    seen: Option<String>,
    _typed: Subscription,
    kind: PhantomData<K>,
}

impl<K: BoxKind> EventEmitter<FieldEvent<K::Value>> for ValueField<K> {}

impl<K: BoxKind> ValueField<K> {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(K::PLACEHOLDER));
        let typed = cx.subscribe_in(&input, window, Self::on_input);
        Self {
            id: id.into(),
            label: label.into(),
            input,
            seen: None,
            _typed: typed,
            kind: PhantomData,
        }
    }

    /// What is in the box, as typed.
    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    /// Follows the timetable. `None` empties the box.
    pub fn sync(
        &mut self,
        value: impl Into<Option<K::Value>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = value.into().map(K::show).unwrap_or_default();
        if self.seen.as_ref() == Some(&shown) {
            return;
        }
        let typed = K::read(&self.input.read(cx).value());
        // why: what was just typed comes back round, and rewriting it would move the caret.
        if typed.is_none() || typed != K::read(&shown) {
            set_text(&self.input, shown.clone(), window, cx);
        }
        self.seen = Some(shown);
        cx.notify();
    }

    fn on_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                if let Some(value) = K::read(&self.input.read(cx).value()) {
                    cx.emit(FieldEvent::Commit(value));
                }
                cx.notify();
            }
            InputEvent::Blur => {
                let typed = K::read(&self.input.read(cx).value());
                if let Some(seen) = &self.seen
                    && K::TIDIED
                    && typed.is_some()
                    && typed == K::read(seen)
                {
                    set_text(&self.input, seen.clone(), window, cx);
                }
                cx.emit(FieldEvent::Blur);
            }
            InputEvent::Focus | InputEvent::PressEnter { .. } => {}
        }
    }
}

impl<K: BoxKind> Render for ValueField<K> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = self.input.read(cx).value();
        let invalid = K::FLAGGED && !js::trim(&text).is_empty() && K::read(&text).is_none();
        boxed(self.id.clone(), flagged(&self.label, invalid), &self.input)
            .child(label_line(self.label.clone(), cx))
            .child(input_of(&self.input, self.label.clone(), invalid, cx))
            .test_support()
    }
}

fn set_text(input: &Entity<InputState>, text: String, window: &mut Window, cx: &mut App) {
    input.update(cx, |input, cx| input.set_value(text, window, cx));
}

/// The name of a field as a screen reader is told it.
fn flagged(label: &SharedString, invalid: bool) -> SharedString {
    if invalid {
        format!("{label}, invalid").into()
    } else {
        label.clone()
    }
}

fn column(id: SharedString, name: SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .aria_label(name)
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_0p5()
}

/// A [`column`] around one box: a click in it takes up the box, and a click outside leaves it.
fn boxed(id: SharedString, name: SharedString, input: &Entity<InputState>) -> Stateful<Div> {
    let inside = input.clone();
    let outside = input.clone();
    column(id, name)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            // why: or a focusable panel around the field takes the focus back.
            window.prevent_default();
            inside.update(cx, |input, cx| input.focus(window, cx));
        })
        // why: as in a browser, where a button or the map takes the focus from a box.
        .on_mouse_down_out(move |_, window, cx| {
            if outside.focus_handle(cx).is_focused(window) {
                window.blur(cx);
            }
        })
}

fn label_line(label: SharedString, cx: &App) -> Div {
    div()
        .text_size(px(10.))
        .text_color(cx.theme().muted_foreground)
        .child(label)
}

fn input_of(input: &Entity<InputState>, name: SharedString, invalid: bool, cx: &App) -> Input {
    let danger = cx.theme().danger;
    Input::new(input)
        .aria_label(name)
        .rounded_none()
        .text_xs()
        .when(invalid, |input| input.border_color(danger))
}
