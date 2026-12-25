//! The speed and length boxes of the builder's panels, and what they accept.

use gpui_kit::{
    component::{
        ActiveTheme as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};

/// A number as a browser reads the text of a field.
pub(crate) fn number(raw: &str) -> Option<f64> {
    let text = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if text.is_empty() {
        return Some(0.0);
    }
    let radix = [("0x", 16), ("0o", 8), ("0b", 2)]
        .into_iter()
        .find_map(|(prefix, radix)| {
            let head = text.get(..2)?;
            head.eq_ignore_ascii_case(prefix)
                .then(|| (text.get(2..).unwrap_or_default(), radix))
        });
    match radix {
        Some((digits, radix)) => {
            if digits.is_empty() {
                return None;
            }
            digits.chars().try_fold(0.0, |sum, c| {
                Some(sum * f64::from(radix) + f64::from(c.to_digit(radix)?))
            })
        }
        None => text.parse().ok(),
    }
}

/// `None` unless the text is a finite number above 0.
pub fn parse_positive(raw: &str) -> Option<f64> {
    number(raw).filter(|n| n.is_finite() && *n > 0.0)
}

/// `Some(None)` for a blank, which means no change, and `None` for a bad number.
pub fn parse_positive_or_blank(raw: &str) -> Option<Option<f64>> {
    if raw.trim().is_empty() {
        return Some(None);
    }
    parse_positive(raw).map(Some)
}

pub fn parse_positive_pair(first: &str, second: &str) -> Option<(f64, f64)> {
    Some((parse_positive(first)?, parse_positive(second)?))
}

/// What a box says to whoever holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldEvent {
    /// The player has typed. Text set by [`NumberField::set_value`] says nothing.
    Changed,
    /// Enter was pressed in the box.
    Submit,
}

/// A labelled box for one number, with the id `id`.
pub struct NumberField {
    id: SharedString,
    label: SharedString,
    /// why: only a field given this may be left blank.
    blank_means: Option<&'static str>,
    input: Entity<InputState>,
    show_invalid: bool,
    _typed: Subscription,
}

impl EventEmitter<FieldEvent> for NumberField {}

impl NumberField {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        blank_means: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let input = InputState::new(window, cx);
            match blank_means {
                Some(placeholder) => input.placeholder(placeholder),
                None => input,
            }
        });
        let typed = cx.subscribe(&input, |_, _, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                cx.emit(FieldEvent::Changed);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => cx.emit(FieldEvent::Submit),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        Self {
            id: id.into(),
            label: label.into(),
            blank_means,
            input,
            show_invalid: false,
            _typed: typed,
        }
    }

    pub fn value(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    pub fn set_value(
        &mut self,
        value: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value: SharedString = value.into();
        self.input
            .update(cx, |input, cx| input.set_value(value, window, cx));
        cx.notify();
    }

    /// Whether the box is outlined while what is in it would be refused.
    pub fn set_show_invalid(&mut self, show: bool, cx: &mut Context<Self>) {
        if self.show_invalid != show {
            self.show_invalid = show;
            cx.notify();
        }
    }

    fn invalid(&self, cx: &App) -> bool {
        let value = self.value(cx);
        match self.blank_means {
            Some(_) => parse_positive_or_blank(&value).is_none(),
            None => parse_positive(&value).is_none(),
        }
    }
}

impl Render for NumberField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let invalid = self.show_invalid && self.invalid(cx);
        let name = if invalid {
            SharedString::from(format!("{}, refused", self.label))
        } else {
            self.label.clone()
        };
        let theme = cx.theme();
        div()
            .id(self.id.clone())
            .aria_label(name)
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .pb_2()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.input.update(cx, |input, cx| input.focus(window, cx));
                }),
            )
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(self.label.clone()),
            )
            .child(
                Input::new(&self.input)
                    .aria_label(self.label.clone())
                    .rounded_none()
                    .text_xs()
                    .when(invalid, |input| input.border_color(theme.danger)),
            )
            .test_support()
    }
}

/// What the four boxes hold, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackValues {
    pub main_speed: String,
    pub main_length: String,
    pub secondary_speed: String,
    pub secondary_length: String,
}

/// Speed and length for one rail, or two. The boxes have the ids
/// `{prefix}-main-speed`, `-main-length`, `-secondary-speed` and `-secondary-length`.
pub struct TrackValueFields {
    main_speed: Entity<NumberField>,
    main_length: Entity<NumberField>,
    secondary_speed: Entity<NumberField>,
    secondary_length: Entity<NumberField>,
    has_secondary: bool,
    _typed: [Subscription; 4],
}

impl EventEmitter<FieldEvent> for TrackValueFields {}

impl TrackValueFields {
    pub fn new(
        id_prefix: &str,
        main_length_label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut field = |part: &str, label: &'static str, cx: &mut Context<Self>| {
            let id = format!("{id_prefix}-{part}");
            cx.new(|cx| NumberField::new(id, label, None, window, cx))
        };
        let main_speed = field("main-speed", "Main Speed (km/h)", cx);
        let main_length = field("main-length", main_length_label, cx);
        let secondary_speed = field("secondary-speed", "Secondary Speed (km/h)", cx);
        let secondary_length = field("secondary-length", "Secondary Length (m)", cx);
        let typed = [
            &main_speed,
            &main_length,
            &secondary_speed,
            &secondary_length,
        ]
        .map(|field| {
            cx.subscribe(field, |_, _, event: &FieldEvent, cx| {
                cx.emit(*event);
                cx.notify();
            })
        });
        Self {
            main_speed,
            main_length,
            secondary_speed,
            secondary_length,
            has_secondary: false,
            _typed: typed,
        }
    }

    pub fn values(&self, cx: &App) -> TrackValues {
        let read = |field: &Entity<NumberField>| field.read(cx).value(cx).to_string();
        TrackValues {
            main_speed: read(&self.main_speed),
            main_length: read(&self.main_length),
            secondary_speed: read(&self.secondary_speed),
            secondary_length: read(&self.secondary_length),
        }
    }

    /// Fills the boxes, and shows the second rail's if it has one.
    pub fn set(
        &mut self,
        values: &TrackValues,
        has_secondary: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (field, value) in [
            (&self.main_speed, &values.main_speed),
            (&self.main_length, &values.main_length),
            (&self.secondary_speed, &values.secondary_speed),
            (&self.secondary_length, &values.secondary_length),
        ] {
            field.update(cx, |field, cx| field.set_value(value.clone(), window, cx));
        }
        self.has_secondary = has_secondary;
        cx.notify();
    }

    pub fn set_show_invalid(&mut self, show: bool, cx: &mut Context<Self>) {
        for field in [
            &self.main_speed,
            &self.main_length,
            &self.secondary_speed,
            &self.secondary_length,
        ] {
            field.update(cx, |field, cx| field.set_show_invalid(show, cx));
        }
        cx.notify();
    }
}

impl Render for TrackValueFields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.main_speed.clone())
            .child(self.main_length.clone())
            .when(self.has_secondary, |fields| {
                fields
                    .child(div().my_2().h(px(1.)).bg(theme.border))
                    .child(
                        div()
                            .mb_1()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.muted_foreground)
                            .child("Secondary Path"),
                    )
                    .child(self.secondary_speed.clone())
                    .child(self.secondary_length.clone())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn reads_numbers_as_a_browser_does() {
        for (text, value) in [("80", 80.0), (" 2.5 ", 2.5), ("1e3", 1000.0), (".5", 0.5)] {
            assert_eq!(parse_positive(text), Some(value), "{text}");
        }
        assert_eq!(parse_positive("0x10"), Some(16.0));
        for bad in [
            "", " ", "0", "-5", "5e", "Infinity", "inf", "nan", "1,5", "0x",
        ] {
            assert_eq!(parse_positive(bad), None, "{bad}");
        }
    }

    #[core::prelude::v1::test]
    fn a_blank_means_no_change_and_a_bad_number_is_refused() {
        assert_eq!(parse_positive_or_blank("  "), Some(None));
        assert_eq!(parse_positive_or_blank("7"), Some(Some(7.0)));
        assert_eq!(parse_positive_or_blank("0"), None);
        assert_eq!(parse_positive_pair("1", "2"), Some((1.0, 2.0)));
        assert_eq!(parse_positive_pair("1", ""), None);
    }
}
