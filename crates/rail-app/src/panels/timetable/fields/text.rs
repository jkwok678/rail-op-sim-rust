//! Boxes for words.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _,
        input::{InputEvent, InputState},
    },
    prelude::*,
    *,
};
use rail_core::timetable::MAX_SERVICE_REF_LENGTH;

use super::{FieldEvent, boxed, flagged, input_of, label_line, set_text};

const HEADCODE_LABEL: &str = "Headcode";
const CLASH: &str = "Another service has this headcode.";

/// A labelled box for a line of text, with the id `id`. Every keystroke commits.
pub struct TextField {
    id: SharedString,
    label: SharedString,
    input: Entity<InputState>,
    _typed: Subscription,
}

impl EventEmitter<FieldEvent<String>> for TextField {}

impl TextField {
    /// An empty `placeholder` shows none.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let typed = cx.subscribe(&input, |_, input, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                cx.emit(FieldEvent::Commit(input.read(cx).value().to_string()));
            }
            InputEvent::Blur => cx.emit(FieldEvent::Blur),
            InputEvent::Focus | InputEvent::PressEnter { .. } => {}
        });
        Self {
            id: id.into(),
            label: label.into(),
            input,
            _typed: typed,
        }
    }

    /// What is in the box, as typed.
    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    /// Follows the timetable.
    pub fn sync(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).value() != value {
            set_text(&self.input, value.to_owned(), window, cx);
            cx.notify();
        }
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        boxed(self.id.clone(), self.label.clone(), &self.input)
            .child(label_line(self.label.clone(), cx))
            .child(input_of(&self.input, self.label.clone(), false, cx))
            .test_support()
    }
}

fn utf16_length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The box for a service's headcode, with the id `id`. A headcode another service
/// has stays on screen, flagged by a message with the id `{id}-error`, and is not
/// committed. Leaving it there commits the headcode the visit began with.
pub struct HeadcodeField {
    id: SharedString,
    input: Entity<InputState>,
    value: String,
    original: String,
    taken: Vec<String>,
    /// How long the text is, which typing may not add to past the limit.
    length: Rc<Cell<usize>>,
    _typed: Subscription,
}

impl EventEmitter<FieldEvent<String>> for HeadcodeField {}

impl HeadcodeField {
    pub fn new(id: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let length = Rc::new(Cell::new(0));
        let held = length.clone();
        // why: as a browser's maxLength, which stops typing but not text already longer.
        let input = cx.new(|cx| {
            InputState::new(window, cx).validate(move |text, _| {
                let length = utf16_length(text);
                length <= MAX_SERVICE_REF_LENGTH || length <= held.get()
            })
        });
        let typed = cx.subscribe_in(&input, window, Self::on_input);
        Self {
            id: id.into(),
            input,
            value: String::new(),
            original: String::new(),
            taken: Vec::new(),
            length,
            _typed: typed,
        }
    }

    /// What is in the box, as typed.
    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    /// Follows the timetable: this service's headcode, and those of the others.
    pub fn sync(
        &mut self,
        value: &str,
        taken: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.taken != taken {
            self.taken = taken.to_vec();
            cx.notify();
        }
        if self.value != value {
            value.clone_into(&mut self.value);
            if self.input.read(cx).value() != value {
                self.show_value(window, cx);
            }
            cx.notify();
        }
    }

    fn show_value(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.length.set(utf16_length(&self.value));
        set_text(&self.input, self.value.clone(), window, cx);
    }

    fn clashes(&self, text: &str) -> bool {
        text != self.value && self.taken.iter().any(|taken| taken == text)
    }

    fn on_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Focus => self.original.clone_from(&self.value),
            InputEvent::Change => {
                let text = self.input.read(cx).value().to_string();
                self.length.set(utf16_length(&text));
                if !self.taken.contains(&text) {
                    cx.emit(FieldEvent::Commit(text));
                }
                cx.notify();
            }
            InputEvent::Blur => {
                let clash = self.clashes(&self.input.read(cx).value());
                self.show_value(window, cx);
                if clash {
                    cx.emit(FieldEvent::Commit(self.original.clone()));
                }
                cx.emit(FieldEvent::Blur);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {}
        }
    }
}

impl Render for HeadcodeField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clash = self.clashes(&self.input.read(cx).value());
        let label = SharedString::from(HEADCODE_LABEL);
        let error = clash.then(|| {
            div()
                .id(SharedString::from(format!("{}-error", self.id)))
                .aria_label(CLASH)
                .text_size(px(10.))
                .text_color(cx.theme().danger)
                .child(CLASH)
                .test_support()
        });
        boxed(self.id.clone(), flagged(&label, clash), &self.input)
            .child(label_line(label.clone(), cx))
            .child(input_of(&self.input, label, clash, cx))
            .children(error)
            .test_support()
    }
}
