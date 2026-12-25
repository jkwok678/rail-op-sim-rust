//! Asking for the words of a label or the name of an element.

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, IndexPath, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
        input::{Input, InputEvent, InputState},
        select::{Select, SelectEvent, SelectState},
    },
    prelude::*,
    *,
};
use rail_core::{elements::Font, timetable::Cell};
use rail_editor::{
    Editor,
    naming::{self, NameableKind},
    tools::text::PendingText,
};
use rail_session::shortcuts::ShortcutId;

use crate::{
    commands::{Command, Run},
    map_view::MapView,
    shell::AppModel,
};

const WIDTH: f32 = 448.0;

const FONT_FAMILIES: [(&str, &str); 3] = [
    ("Sans (Manrope)", "Manrope"),
    ("Mono (JetBrains Mono)", "JetBrains Mono Variable"),
    ("Serif (Fraunces)", "Fraunces"),
];

const DEFAULT_FAMILY: &str = "JetBrains Mono Variable";
const DEFAULT_POINT_SIZE: f64 = 12.0;

#[derive(Clone, Copy)]
enum StyleToggle {
    Bold,
    Italic,
    Underline,
    Strikethrough,
}

const STYLE_TOGGLES: [(StyleToggle, &str, &str, &str); 4] = [
    (StyleToggle::Bold, "text-style-bold", "B", "Bold"),
    (StyleToggle::Italic, "text-style-italic", "I", "Italic"),
    (
        StyleToggle::Underline,
        "text-style-underline",
        "U",
        "Underline",
    ),
    (
        StyleToggle::Strikethrough,
        "text-style-strikethrough",
        "S",
        "Strikethrough",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    Text(PendingText),
    Name(Cell, NameableKind),
}

fn wanted(editor: &Editor) -> Option<Shown> {
    if let Some(pending) = editor.label.pending {
        Some(Shown::Text(pending))
    } else {
        editor
            .label
            .pending_name
            .map(|(cell, kind)| Shown::Name(cell, kind))
    }
}

fn kind_title(kind: NameableKind) -> &'static str {
    match kind {
        NameableKind::NamedLocation => "Name Location",
        NameableKind::Concourse => "Name Concourse",
        NameableKind::Platform => "Name Platform",
        NameableKind::BridgeUnderpass => "Name Bridge / Underpass",
    }
}

fn hsla_to_hex(color: Hsla) -> String {
    let rgb = Rgba::from(color);
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    format!("#{:02x}{:02x}{:02x}", byte(rgb.r), byte(rgb.g), byte(rgb.b))
}

fn hex_to_hsla(hex: &str) -> Option<Hsla> {
    let hex = hex.strip_prefix('#')?;
    let bytes = match hex.len() {
        3 => {
            let mut chars = hex.chars();
            let dup = |c: char| u8::from_str_radix(&format!("{c}{c}"), 16).ok();
            [
                dup(chars.next()?)?,
                dup(chars.next()?)?,
                dup(chars.next()?)?,
            ]
        }
        6 => [
            u8::from_str_radix(hex.get(0..2)?, 16).ok()?,
            u8::from_str_radix(hex.get(2..4)?, 16).ok()?,
            u8::from_str_radix(hex.get(4..6)?, 16).ok()?,
        ],
        _ => return None,
    };
    Some(Hsla::from(Rgba {
        r: f32::from(bytes[0]) / 255.0,
        g: f32::from(bytes[1]) / 255.0,
        b: f32::from(bytes[2]) / 255.0,
        a: 1.0,
    }))
}

fn default_font(foreground: Hsla) -> Font {
    Font {
        family: DEFAULT_FAMILY.to_owned(),
        point_size: DEFAULT_POINT_SIZE,
        bold: Some(false),
        italic: Some(false),
        underline: Some(false),
        strikethrough: Some(false),
        color: Some(hsla_to_hex(foreground)),
    }
}

fn load_font(existing: &Font, foreground: Hsla) -> Font {
    let defaults = default_font(foreground);
    Font {
        family: existing.family.clone(),
        point_size: existing.point_size,
        bold: Some(existing.bold.unwrap_or(defaults.bold.unwrap_or(false))),
        italic: Some(existing.italic.unwrap_or(defaults.italic.unwrap_or(false))),
        underline: Some(
            existing
                .underline
                .unwrap_or(defaults.underline.unwrap_or(false)),
        ),
        strikethrough: Some(
            existing
                .strikethrough
                .unwrap_or(defaults.strikethrough.unwrap_or(false)),
        ),
        color: Some(
            existing
                .color
                .clone()
                .unwrap_or_else(|| hsla_to_hex(foreground)),
        ),
    }
}

fn format_point_size(size: f64) -> String {
    if size.fract() == 0.0 && size.abs() < 1e9 {
        format!("{}", size as i64)
    } else {
        size.to_string()
    }
}

fn parse_point_size(raw: &str) -> f64 {
    let parsed = raw.trim().parse::<f64>().unwrap_or(0.0);
    if parsed.is_finite() {
        parsed.max(1.0)
    } else {
        1.0
    }
}

fn font_style_on(font: &Font, toggle: StyleToggle) -> bool {
    match toggle {
        StyleToggle::Bold => font.bold.unwrap_or(false),
        StyleToggle::Italic => font.italic.unwrap_or(false),
        StyleToggle::Underline => font.underline.unwrap_or(false),
        StyleToggle::Strikethrough => font.strikethrough.unwrap_or(false),
    }
}

fn flip_font_style(font: &mut Font, toggle: StyleToggle) {
    let slot = match toggle {
        StyleToggle::Bold => &mut font.bold,
        StyleToggle::Italic => &mut font.italic,
        StyleToggle::Underline => &mut font.underline,
        StyleToggle::Strikethrough => &mut font.strikethrough,
    };
    *slot = Some(!slot.unwrap_or(false));
}

fn family_index(family: &str) -> Option<IndexPath> {
    FONT_FAMILIES
        .iter()
        .position(|(_, value)| *value == family)
        .map(|row| IndexPath::default().row(row))
}

fn family_value_for_label(label: &str) -> Option<&'static str> {
    FONT_FAMILIES
        .iter()
        .find(|(text, _)| *text == label)
        .map(|(_, value)| *value)
}

pub struct LabelDialogs {
    editor: Entity<Editor>,
    shown: Option<Shown>,
    shown_revision: Option<u64>,
    font: Font,
    content: Entity<InputState>,
    size_input: Entity<InputState>,
    family_select: Entity<SelectState<Vec<SharedString>>>,
    color_picker: Entity<ColorPickerState>,
    focus: FocusHandle,
    before: Option<FocusHandle>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    styles: [FocusHandle; 4],
    _subscriptions: Vec<Subscription>,
}

impl LabelDialogs {
    pub fn new(
        app: Entity<AppModel>,
        _map: Entity<MapView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = app.read(cx).editor().clone();
        let foreground = cx.theme().foreground;
        let font = default_font(foreground);
        let content = cx.new(|cx| InputState::new(window, cx));
        let size_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(format_point_size(DEFAULT_POINT_SIZE))
        });
        let labels: Vec<SharedString> = FONT_FAMILIES
            .iter()
            .map(|(label, _)| SharedString::from(*label))
            .collect();
        let family_select =
            cx.new(|cx| SelectState::new(labels, family_index(DEFAULT_FAMILY), window, cx));
        let color_picker = cx.new(|cx| {
            let mut state = ColorPickerState::new(window, cx);
            state.set_value(foreground, window, cx);
            state
        });
        let handle = || cx.focus_handle().tab_stop(true);
        let cancel = handle();
        let confirm = handle();
        let styles = std::array::from_fn(|_| handle());
        let subscriptions = vec![
            cx.observe_in(&editor, window, |this, _, window, cx| {
                this.sync(window, cx);
            }),
            cx.subscribe_in(&content, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit(cx);
                }
            }),
            cx.subscribe_in(
                &size_input,
                window,
                |this, input, event: &InputEvent, _, cx| match event {
                    InputEvent::Change => {
                        this.font.point_size = parse_point_size(&input.read(cx).value());
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.submit(cx),
                    InputEvent::Focus | InputEvent::Blur => {}
                },
            ),
            cx.subscribe_in(
                &family_select,
                window,
                |this, _, event: &SelectEvent<Vec<SharedString>>, _, cx| {
                    if let SelectEvent::Confirm(Some(label)) = event
                        && let Some(value) = family_value_for_label(label.as_ref())
                    {
                        this.font.family = value.to_owned();
                        cx.notify();
                    }
                },
            ),
            cx.subscribe_in(
                &color_picker,
                window,
                |this, _, event: &ColorPickerEvent, _, cx| {
                    if let ColorPickerEvent::Change(Some(color)) = event {
                        this.font.color = Some(hsla_to_hex(*color));
                        cx.notify();
                    }
                },
            ),
        ];
        let mut dialogs = Self {
            editor,
            shown: None,
            shown_revision: None,
            font,
            content,
            size_input,
            family_select,
            color_picker,
            focus: cx.focus_handle(),
            before: None,
            cancel,
            confirm,
            styles,
            _subscriptions: subscriptions,
        };
        dialogs.sync(window, cx);
        dialogs
    }

    fn holds(&self, handle: &FocusHandle) -> bool {
        [&self.focus, &self.cancel, &self.confirm]
            .into_iter()
            .chain(&self.styles)
            .any(|own| own == handle)
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (next, revision) = {
            let editor = self.editor.read(cx);
            (wanted(editor), editor.revision())
        };
        if next == self.shown {
            if let Some(Shown::Name(cell, kind)) = next
                && self.shown_revision != Some(revision)
            {
                self.shown_revision = Some(revision);
                let name = naming::name_at(self.editor.read(cx).map(), cell.gx, cell.gy, kind)
                    .unwrap_or_default();
                self.content.update(cx, |input, cx| {
                    input.set_value(name, window, cx);
                });
                cx.notify();
            }
            return;
        }
        let had = std::mem::replace(&mut self.shown, next);
        self.shown_revision = next.map(|_| revision);
        if had.is_none() {
            self.before = window.focused(cx);
        }
        match next {
            Some(shown) => {
                self.load_draft(shown, window, cx);
                self.content.update(cx, |input, cx| {
                    input.focus(window, cx);
                });
            }
            None => {
                let ours = self.focus.contains_focused(window, cx)
                    || window.focused(cx).is_none_or(|at| self.holds(&at));
                if let Some(before) = self.before.take().filter(|_| ours) {
                    before.focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    fn load_draft(&mut self, shown: Shown, window: &mut Window, cx: &mut Context<Self>) {
        let foreground = cx.theme().foreground;
        let (value, placeholder, font) = {
            let editor = self.editor.read(cx);
            match shown {
                Shown::Text(PendingText::Place(_)) => (
                    String::new(),
                    "Enter text\u{2026}",
                    Some(default_font(foreground)),
                ),
                Shown::Text(PendingText::Edit(id)) => {
                    let text = editor.map().text(id);
                    let content = text
                        .map(|text| text.readable_text().to_owned())
                        .unwrap_or_default();
                    let font = text.map_or_else(
                        || default_font(foreground),
                        |text| load_font(text.font(), foreground),
                    );
                    (content, "Enter text\u{2026}", Some(font))
                }
                Shown::Name(cell, kind) => {
                    let name =
                        naming::name_at(editor.map(), cell.gx, cell.gy, kind).unwrap_or_default();
                    (name, "Enter name\u{2026}", None)
                }
            }
        };
        self.content.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            input.set_value(value, window, cx);
        });
        if let Some(font) = font {
            let size_text = format_point_size(font.point_size);
            let selected = family_index(&font.family);
            let color = font
                .color
                .as_deref()
                .and_then(hex_to_hsla)
                .unwrap_or(foreground);
            self.font = font;
            self.size_input.update(cx, |input, cx| {
                input.set_value(size_text, window, cx);
            });
            self.family_select.update(cx, |select, cx| {
                select.set_selected_index(selected, window, cx);
            });
            self.color_picker.update(cx, |picker, cx| {
                picker.set_value(color, window, cx);
            });
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.escape();
            cx.notify();
        });
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown else {
            return;
        };
        let value = self.content.read(cx).value().to_string();
        match shown {
            Shown::Text(PendingText::Place(at)) => {
                let font = self.font.clone();
                self.editor.update(cx, |editor, cx| {
                    editor.place_text(at, &value, font);
                    cx.notify();
                });
            }
            Shown::Text(PendingText::Edit(id)) => {
                let font = self.font.clone();
                self.editor.update(cx, |editor, cx| {
                    editor.update_text(id, &value, Some(font));
                    cx.notify();
                });
            }
            Shown::Name(cell, kind) => {
                self.editor.update(cx, |editor, cx| {
                    editor.name_element(cell, &value, kind);
                    cx.notify();
                });
            }
        }
    }

    /// why: nothing typed at a box may reach the map behind it, except commands for the window itself.
    fn on_run(&mut self, run: &Run, _window: &mut Window, cx: &mut Context<Self>) {
        match run.0 {
            Command::Theme(_) | Command::CloseWindow | Command::Minimize | Command::ZoomWindow => {
                cx.propagate();
            }
            Command::Key(ShortcutId::Escape) => self.cancel(cx),
            _ => {}
        }
    }

    fn font_fields(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let family_placeholder = self.font.family.clone();
        let family_row = div()
            .flex()
            .flex_1()
            .min_w_0()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child("Font"),
            )
            .child(
                Select::new(&self.family_select)
                    .id("text-font")
                    .accessibility_label("Font")
                    .placeholder(family_placeholder)
                    .small()
                    .w_full(),
            );
        let size_row = div()
            .flex()
            .w(px(80.))
            .flex_none()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child("Size"),
            )
            .child(
                div()
                    .id("text-size")
                    .aria_label("Size")
                    .child(Input::new(&self.size_input).small())
                    .test_support(),
            );
        let style_buttons = STYLE_TOGGLES.into_iter().zip(&self.styles).map(
            |((toggle, id, glyph, name), focus)| {
                let on = font_style_on(&self.font, toggle);
                let button = Button::new(id)
                    .small()
                    .size(px(32.))
                    .p_0()
                    .accessibility_label(name)
                    .tooltip(name)
                    .selected(on)
                    .toggled(on)
                    .track_focus(focus)
                    .child(
                        div()
                            .map(|el| match toggle {
                                StyleToggle::Bold => el.font_weight(FontWeight::BOLD),
                                StyleToggle::Italic => el.italic(),
                                StyleToggle::Underline => el.underline(),
                                StyleToggle::Strikethrough => el.line_through(),
                            })
                            .child(glyph),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        flip_font_style(&mut this.font, toggle);
                        cx.notify();
                    }));
                if on {
                    button.primary()
                } else {
                    button.outline()
                }
            },
        );
        let style_row = div()
            .flex()
            .items_end()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(muted)
                            .child("Style"),
                    )
                    .child(div().flex().gap_1().children(style_buttons)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(muted)
                            .child("Color"),
                    )
                    .child(
                        ColorPicker::new(&self.color_picker)
                            .accessibility_label("Color")
                            .accessibility_id("text-color")
                            .small(),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().flex().gap_3().child(family_row).child(size_row))
            .child(style_row)
    }
}

impl Render for LabelDialogs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(shown) = self.shown else {
            return div().absolute().into_any_element();
        };
        let (title, input_id, input_label) = match shown {
            Shown::Text(PendingText::Place(_)) => ("Add Text", "text-content", "Content"),
            Shown::Text(PendingText::Edit(_)) => ("Edit Text", "text-content", "Content"),
            Shown::Name(_, kind) => (kind_title(kind), "name-content", "Label"),
        };
        let extra = matches!(shown, Shown::Text(_)).then(|| self.font_fields(cx));
        let theme = cx.theme();
        let cancel = Button::new("label-dialog-cancel")
            .outline()
            .small()
            .label("Cancel")
            .track_focus(&self.cancel)
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
        let confirm = Button::new("label-dialog-confirm")
            .primary()
            .small()
            .label("Confirm")
            .track_focus(&self.confirm)
            .on_click(cx.listener(|this, _, _, cx| this.submit(cx)));
        let card = div()
            .id("label-dialog")
            .relative()
            .occlude()
            .w(px(WIDTH))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .border_1()
            .border_color(theme.foreground.opacity(0.1))
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_xs()
            .shadow_lg()
            .role(Role::Dialog)
            .aria_label(title)
            .on_action(cx.listener(Self::on_run))
            // why: a press on the box is not one beside it.
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("label-dialog-title")
                    .aria_label(title)
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title)
                    .test_support(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.muted_foreground)
                            .child(input_label),
                    )
                    .child(
                        div()
                            .id(input_id)
                            .aria_label(input_label)
                            .child(Input::new(&self.content).small())
                            .test_support(),
                    ),
            )
            .children(extra)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(confirm),
            )
            .test_support()
            .focus_trap("label-dialog", &self.focus);
        div()
            .id("label-dialog-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(black().opacity(0.1))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.prevent_default();
                    this.cancel(cx);
                }),
            )
            .child(card)
            .into_any_element()
    }
}
