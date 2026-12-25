//! The speed and length of a stretch of track, and the heatmaps.

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonRounded, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};
use rail_core::{
    js,
    timetable::Cell,
    track::{
        DEFAULT_MAIN_LENGTH, DEFAULT_MAIN_SPEED, DEFAULT_SECONDARY_LENGTH, DEFAULT_SECONDARY_SPEED,
        TRACK_COLOR_BOTH, TRACK_COLOR_LENGTH, TRACK_COLOR_SPEED,
    },
    units::{format_imperial_length, round1},
};
use rail_editor::{
    Editor,
    heatmap::{HeatmapKind, heatmap_key},
    tools::{Tool, section::SectionEdit},
};
use rail_session::{plural::plural, shortcuts::ShortcutId};

use super::value_fields::{FieldEvent, TrackValueFields, TrackValues, parse_positive_pair};
use crate::{
    commands::{Command, Run},
    map_view::MapView,
    platform,
    shell::AppModel,
};

const WIDTH: Pixels = px(320.);
const DIALOG_WIDTH: Pixels = px(448.);

const MPH_PER_KMH: f64 = 1.0 / 1.609_344;
const M_PER_CHAIN: f64 = 20.1168;
const YARDS_PER_CHAIN: f64 = 22.0;
const CHAINS_PER_MILE: f64 = 80.0;
const M_PER_YARD: f64 = 0.9144;

const HEATMAPS: [(HeatmapKind, &str, &str, &str); 2] = [
    (HeatmapKind::Speed, "heatmap-speed", "Speed", "km/h"),
    (HeatmapKind::Length, "heatmap-length", "Length", "m"),
];

const RESTORE_ALL_TITLE: &str = "Restore all defaults?";
const RESTORE_ALL_CONFIRM: &str = "Restore all defaults";
const RESTORE_ALL_DESCRIPTION: &str = "Every track in the railway goes back to 200 km/h and 100 m, including track out of view. Directions stay as they are. Undo brings the old values back.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LengthField {
    Metres,
    Chains,
    Yards,
    Miles,
}

impl LengthField {
    fn factor_to_metres(self) -> f64 {
        match self {
            Self::Metres => 1.0,
            Self::Chains => M_PER_CHAIN,
            Self::Yards => M_PER_YARD,
            Self::Miles => CHAINS_PER_MILE * M_PER_CHAIN,
        }
    }
}

/// The state of the selected stretch of track from the map.
#[derive(Debug, Clone, PartialEq)]
struct SectionMetrics {
    count: usize,
    has_secondary: bool,
    total_length: f64,
    first_main_speed: f64,
    first_secondary: Option<(f64, f64)>,
}

/// What the section form last synced from, so edits to the draft survive unrelated renders.
#[derive(Debug, Clone, PartialEq)]
struct FormSource {
    visible: bool,
    cells: Vec<Cell>,
    total_length: f64,
    revision: u64,
}

struct UnitConverter {
    kmh: Entity<InputState>,
    mph: Entity<InputState>,
    metres: Entity<InputState>,
    chains: Entity<InputState>,
    yards: Entity<InputState>,
    miles: Entity<InputState>,
    /// why: programmatic `set_value` calls must not bounce back through the change handler.
    updating: bool,
}

impl UnitConverter {
    fn new(window: &mut Window, cx: &mut Context<SectionPanel>) -> Self {
        let mut field = |default: &'static str, cx: &mut Context<SectionPanel>| {
            cx.new(|cx| InputState::new(window, cx).default_value(default))
        };
        Self {
            kmh: field("200", cx),
            mph: field("124", cx),
            metres: field("100", cx),
            chains: field("5.0", cx),
            yards: field("109.4", cx),
            miles: field("0.06", cx),
            updating: false,
        }
    }

    fn all(&self) -> [&Entity<InputState>; 6] {
        [
            &self.kmh,
            &self.mph,
            &self.metres,
            &self.chains,
            &self.yards,
            &self.miles,
        ]
    }

    fn set_input(
        input: &Entity<InputState>,
        value: String,
        window: &mut Window,
        cx: &mut Context<SectionPanel>,
    ) {
        input.update(cx, |input, cx| input.set_value(value, window, cx));
    }

    fn update_kmh(&mut self, window: &mut Window, cx: &mut Context<SectionPanel>) {
        if self.updating {
            return;
        }
        let raw = self.kmh.read(cx).value().to_string();
        if let Some(n) = parse_non_negative(&raw) {
            self.updating = true;
            Self::set_input(
                &self.mph,
                js::number_to_string(round1(n * MPH_PER_KMH)),
                window,
                cx,
            );
            self.updating = false;
        }
    }

    fn update_mph(&mut self, window: &mut Window, cx: &mut Context<SectionPanel>) {
        if self.updating {
            return;
        }
        let raw = self.mph.read(cx).value().to_string();
        if let Some(n) = parse_non_negative(&raw) {
            self.updating = true;
            Self::set_input(
                &self.kmh,
                js::number_to_string(round1(n / MPH_PER_KMH)),
                window,
                cx,
            );
            self.updating = false;
        }
    }

    fn update_length(
        &mut self,
        field: LengthField,
        window: &mut Window,
        cx: &mut Context<SectionPanel>,
    ) {
        if self.updating {
            return;
        }
        let raw = match field {
            LengthField::Metres => self.metres.read(cx).value().to_string(),
            LengthField::Chains => self.chains.read(cx).value().to_string(),
            LengthField::Yards => self.yards.read(cx).value().to_string(),
            LengthField::Miles => self.miles.read(cx).value().to_string(),
        };
        let Some(n) = parse_non_negative(&raw) else {
            return;
        };
        let m = if field == LengthField::Metres {
            n
        } else {
            js::round(n * field.factor_to_metres())
        };
        let total_yards = m / M_PER_YARD;
        let total_chains = total_yards / YARDS_PER_CHAIN;
        let ch = js::number_to_string(round1(total_chains));
        let yd = js::number_to_string(round1(total_yards));
        let mi = js::number_to_string(round1(total_chains / CHAINS_PER_MILE));
        let m_text = js::number_to_string(m);

        self.updating = true;
        if field != LengthField::Metres {
            Self::set_input(&self.metres, m_text, window, cx);
        }
        if field != LengthField::Chains {
            Self::set_input(&self.chains, ch, window, cx);
        }
        if field != LengthField::Yards {
            Self::set_input(&self.yards, yd, window, cx);
        }
        if field != LengthField::Miles {
            Self::set_input(&self.miles, mi, window, cx);
        }
        self.updating = false;
    }

    fn imperial(&self, cx: &App) -> String {
        let raw = self.metres.read(cx).value();
        let m = parse_non_negative(&raw).unwrap_or(0.0);
        format_imperial_length(m)
    }
}

pub struct SectionPanel {
    app: Entity<AppModel>,
    editor: Entity<Editor>,
    fields: Entity<TrackValueFields>,
    converter: UnitConverter,
    source: Option<FormSource>,
    applying: bool,
    confirming_restore_all: bool,
    dialog_focus: FocusHandle,
    dialog_cancel: FocusHandle,
    dialog_confirm: FocusHandle,
    before_dialog: Option<FocusHandle>,
    scroll: ScrollHandle,
    _observe: Vec<Subscription>,
}

impl SectionPanel {
    pub fn new(
        app: Entity<AppModel>,
        _map: Entity<MapView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = app.read(cx).editor().clone();
        let fields = cx.new(|cx| {
            TrackValueFields::new("section", "Main Length \u{2014} total (m)", window, cx)
        });
        let converter = UnitConverter::new(window, cx);
        let mut observe = vec![
            cx.observe_in(&editor, window, |this, _, window, cx| {
                this.sync(window, cx);
                cx.notify();
            }),
            cx.observe(&app, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &fields,
                window,
                |this, _, event: &FieldEvent, window, cx| match event {
                    FieldEvent::Submit => this.apply(window, cx),
                    FieldEvent::Changed => cx.notify(),
                },
            ),
        ];

        for (index, input) in converter.all().into_iter().enumerate() {
            observe.push(cx.subscribe_in(
                input,
                window,
                move |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        match index {
                            0 => this.converter.update_kmh(window, cx),
                            1 => this.converter.update_mph(window, cx),
                            2 => this
                                .converter
                                .update_length(LengthField::Metres, window, cx),
                            3 => this
                                .converter
                                .update_length(LengthField::Chains, window, cx),
                            4 => this.converter.update_length(LengthField::Yards, window, cx),
                            _ => this.converter.update_length(LengthField::Miles, window, cx),
                        }
                        cx.notify();
                    }
                    // why: in the section editor, Enter submits from any input including the converter.
                    InputEvent::PressEnter { .. } => this.apply(window, cx),
                    InputEvent::Focus | InputEvent::Blur => {}
                },
            ));
        }

        let mut panel = Self {
            app,
            editor,
            fields,
            converter,
            source: None,
            applying: false,
            confirming_restore_all: false,
            dialog_focus: cx.focus_handle(),
            dialog_cancel: cx.focus_handle().tab_stop(true),
            dialog_confirm: cx.focus_handle().tab_stop(true),
            before_dialog: None,
            scroll: ScrollHandle::new(),
            _observe: observe,
        };
        panel.sync(window, cx);
        panel
    }

    fn section_metrics(editor: &Editor) -> Option<SectionMetrics> {
        let section = &editor.section;
        if section.start.is_none() || section.end.is_none() || section.cells.is_empty() {
            return None;
        }
        let map = editor.map();
        let mut tracks = Vec::with_capacity(section.cells.len());
        for cell in &section.cells {
            if let Some(track) = map.track_at(cell.gx, cell.gy) {
                tracks.push(track);
            }
        }
        let first = tracks.first()?;
        let first_secondary = first
            .kind()
            .has_secondary_path()
            .then(|| (first.secondary_speed(), first.secondary_length()));
        let total_length = tracks.iter().map(|t| t.main_length).sum();
        let has_secondary = tracks.iter().any(|t| t.kind().has_secondary_path());
        Some(SectionMetrics {
            count: section.cells.len(),
            has_secondary,
            total_length,
            first_main_speed: first.main_speed,
            first_secondary,
        })
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let metrics = Self::section_metrics(editor);
        let visible = metrics.is_some();
        let total_length = metrics.as_ref().map_or(0.0, |m| m.total_length);
        let revision = editor.revision();
        let cells = if visible {
            editor.section.cells.clone()
        } else {
            Vec::new()
        };

        let shown = editor.tool() == Tool::Section || !editor.section.cells.is_empty();
        if !shown && self.confirming_restore_all {
            self.close_restore_dialog(window, cx);
        }

        let next = FormSource {
            visible,
            cells,
            total_length,
            revision,
        };
        if self.source.as_ref() == Some(&next) {
            return;
        }
        self.source = Some(next);

        if let Some(metrics) = metrics {
            let previous = self.fields.read(cx).values(cx);
            let (secondary_speed, secondary_length) = match metrics.first_secondary {
                Some((speed, length)) => {
                    (js::number_to_string(speed), js::number_to_string(length))
                }
                None => (
                    if previous.secondary_speed.is_empty() {
                        js::number_to_string(DEFAULT_SECONDARY_SPEED)
                    } else {
                        previous.secondary_speed
                    },
                    if previous.secondary_length.is_empty() {
                        js::number_to_string(DEFAULT_SECONDARY_LENGTH)
                    } else {
                        previous.secondary_length
                    },
                ),
            };
            let values = TrackValues {
                main_speed: js::number_to_string(metrics.first_main_speed),
                main_length: js::number_to_string(metrics.total_length),
                secondary_speed,
                secondary_length,
            };
            self.fields.update(cx, |fields, cx| {
                fields.set(&values, metrics.has_secondary, window, cx);
                fields.set_show_invalid(false, cx);
            });
        } else {
            self.fields.update(cx, |fields, cx| {
                fields.set_show_invalid(false, cx);
            });
        }
    }

    fn apply(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.applying {
            return;
        }
        self.applying = true;
        let payload = {
            let editor = self.editor.read(cx);
            let metrics = Self::section_metrics(editor);
            metrics.and_then(|metrics| {
                let values = self.fields.read(cx).values(cx);
                parse_section_edit_payload(&values, metrics.count, metrics.has_secondary)
            })
        };
        match payload {
            Some(edit) => {
                self.fields
                    .update(cx, |fields, cx| fields.set_show_invalid(false, cx));
                self.editor.update(cx, |editor, cx| {
                    editor.apply_section_edit(edit);
                    // why: closing drops the route tint, and the speed and length colours stay so the edit remains visible.
                    editor.clear_section();
                    cx.notify();
                });
            }
            None => {
                if Self::section_metrics(self.editor.read(cx)).is_some() {
                    self.fields
                        .update(cx, |fields, cx| fields.set_show_invalid(true, cx));
                }
            }
        }
        self.applying = false;
        cx.notify();
    }

    fn restore_section(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.editor.read(cx).section.cells.len();
        if count == 0 {
            return;
        }
        let has_secondary =
            Self::section_metrics(self.editor.read(cx)).is_some_and(|m| m.has_secondary);
        self.editor.update(cx, |editor, cx| {
            editor.restore_section();
            cx.notify();
        });
        let values = TrackValues {
            main_speed: js::number_to_string(DEFAULT_MAIN_SPEED),
            main_length: js::number_to_string(DEFAULT_MAIN_LENGTH * count as f64),
            secondary_speed: js::number_to_string(DEFAULT_SECONDARY_SPEED),
            secondary_length: js::number_to_string(DEFAULT_SECONDARY_LENGTH),
        };
        self.fields.update(cx, |fields, cx| {
            fields.set(&values, has_secondary, window, cx);
            fields.set_show_invalid(false, cx);
        });
        cx.notify();
    }

    fn cancel_section(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.clear_section();
            cx.notify();
        });
        cx.notify();
    }

    fn open_restore_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirming_restore_all {
            return;
        }
        self.before_dialog = window.focused(cx);
        self.confirming_restore_all = true;
        self.dialog_cancel.focus(window, cx);
        cx.notify();
    }

    fn close_restore_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.confirming_restore_all {
            return;
        }
        self.confirming_restore_all = false;
        let ours = self.dialog_focus.contains_focused(window, cx)
            || window
                .focused(cx)
                .is_none_or(|at| at == self.dialog_cancel || at == self.dialog_confirm);
        if let Some(before) = self.before_dialog.take().filter(|_| ours) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn confirm_restore_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_restore_dialog(window, cx);
        self.editor.update(cx, |editor, cx| {
            editor.restore_all_defaults();
            cx.notify();
        });
        cx.notify();
    }

    /// why: nothing typed at the confirmation dialog may reach the map or cancel the section behind it.
    fn on_dialog_run(&mut self, run: &Run, window: &mut Window, cx: &mut Context<Self>) {
        match run.0 {
            Command::Theme(_) | Command::CloseWindow | Command::Minimize | Command::ZoomWindow => {
                cx.propagate();
            }
            Command::Key(ShortcutId::Escape) => self.close_restore_dialog(window, cx),
            _ => {}
        }
    }

    fn heatmap_controls(&self, cx: &mut Context<Self>) -> Div {
        let heatmap = self.editor.read(cx).heatmap;
        let buttons = HEATMAPS.into_iter().map(|(kind, id, label, _)| {
            let active = heatmap == Some(kind);
            let button = small(id)
                .label(label)
                .selected(active)
                .toggled(active)
                .tooltip(label);
            let button = if active {
                button.primary()
            } else {
                button.outline()
            };
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.editor.update(cx, |editor, cx| {
                    editor.toggle_heatmap(kind);
                    cx.notify();
                });
            }))
        });
        let row = div()
            .id("heatmap-controls")
            .aria_label("Heatmap")
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .mr_auto()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Heatmap"),
            )
            .children(buttons)
            .test_support();
        let shown = HEATMAPS
            .into_iter()
            .find(|&(kind, _, _, _)| Some(kind) == heatmap);
        div()
            .flex()
            .flex_col()
            .child(row)
            .children(shown.map(|(kind, _, _, unit)| self.heatmap_key(kind, unit, cx)))
    }

    fn heatmap_key(
        &self,
        kind: HeatmapKind,
        unit: &'static str,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let red_high = self.app.read(cx).settings().heatmap_red_high;
        let stops = heatmap_key(kind, red_high);
        let theme = cx.theme();
        let direction = if red_high {
            "low end violet, high end red"
        } else {
            "low end red, high end violet"
        };

        let segments = stops.windows(2).enumerate().filter_map(|(i, pair)| {
            let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
                return None;
            };
            let span = (b.position - a.position) as f32;
            Some(
                div()
                    .id(SharedString::from(format!("heatmap-seg-{i}")))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(a.position as f32))
                    .w(relative(span))
                    .bg(linear_gradient(
                        90.0,
                        linear_color_stop(rgb(a.colour), 0.0),
                        linear_color_stop(rgb(b.colour), 1.0),
                    )),
            )
        });

        let bar = div()
            .id("heatmap-bar")
            .aria_label(SharedString::from(format!(
                "Heatmap key, in {unit}: {direction}"
            )))
            .relative()
            .w_full()
            .h(px(10.))
            .border_1()
            .border_color(theme.border)
            .children(segments)
            .test_support();

        let labels = stops.iter().enumerate().map(|(i, stop)| {
            let text = js::number_to_string(stop.value);
            div()
                .id(SharedString::from(format!("heatmap-stop-{i}")))
                .aria_label(SharedString::from(format!(
                    "{text} {unit} #{:06x}",
                    stop.colour
                )))
                .absolute()
                .top_0()
                .left(relative(stop.position as f32))
                .w(px(36.))
                .ml(px(-18.))
                .text_center()
                .child(text)
                .test_support()
        });

        div()
            .id("heatmap-key")
            .aria_label(SharedString::from(format!("Heatmap key, in {unit}")))
            .mx_3()
            .mt_2()
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .relative()
                    .mt_1()
                    .h_3()
                    .text_size(px(10.))
                    .text_color(theme.muted_foreground)
                    .children(labels),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(10.))
                    .text_color(theme.muted_foreground)
                    .child(unit),
            )
            .test_support()
    }

    fn converter_input(
        id: &'static str,
        label: &'static str,
        input: &Entity<InputState>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focus = input.clone();
        let theme = cx.theme();
        div()
            .id(id)
            .aria_label(label)
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_0p5()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, window, cx| {
                    focus.update(cx, |input, cx| input.focus(window, cx));
                }),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(theme.muted_foreground)
                    .child(label),
            )
            .child(Input::new(input).aria_label(label).rounded_none().text_xs())
            .test_support()
    }

    fn converter_row(
        left: (&'static str, &'static str, &Entity<InputState>),
        right: (&'static str, &'static str, &Entity<InputState>),
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(Self::converter_input(left.0, left.1, left.2, cx))
            .child(
                div()
                    .pt(px(14.))
                    .text_color(cx.theme().muted_foreground)
                    .child("="),
            )
            .child(Self::converter_input(right.0, right.1, right.2, cx))
    }

    fn unit_converter(&self, cx: &mut Context<Self>) -> Div {
        let imperial = self.converter.imperial(cx);
        let border = cx.theme().border;
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .child(div().my_2().h(px(1.)).bg(border))
            .child(
                div()
                    .mb_2()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child("Converter"),
            )
            .child(div().mb_2().child(Self::converter_row(
                ("section-conv-kmh", "km/h", &self.converter.kmh),
                ("section-conv-mph", "mph", &self.converter.mph),
                cx,
            )))
            .child(div().mb_1p5().child(Self::converter_row(
                ("section-conv-m", "metres", &self.converter.metres),
                ("section-conv-ch", "chains", &self.converter.chains),
                cx,
            )))
            .child(div().mb_1().child(Self::converter_row(
                ("section-conv-yd", "yards", &self.converter.yards),
                ("section-conv-mi", "miles", &self.converter.miles),
                cx,
            )))
            .child(
                line("section-conv-imperial", imperial)
                    .mb_1()
                    .text_size(px(10.))
                    .text_color(muted)
                    .test_support(),
            )
    }

    fn track_status_legend(cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = [
            (
                Some(TRACK_COLOR_SPEED),
                "Red",
                format!(
                    "speed differs from {} km/h",
                    js::number_to_string(DEFAULT_MAIN_SPEED)
                ),
            ),
            (
                Some(TRACK_COLOR_LENGTH),
                "Yellow",
                format!(
                    "length differs from {} m",
                    js::number_to_string(DEFAULT_MAIN_LENGTH)
                ),
            ),
            (
                Some(TRACK_COLOR_BOTH),
                "Blue",
                "both speed and length differ".to_owned(),
            ),
            (None, "Untinted", "still at the defaults".to_owned()),
        ];
        let description = format!(
            "While a section is selected, track on the map is coloured by how it differs from the defaults ({} km/h, {} m per track):",
            js::number_to_string(DEFAULT_MAIN_SPEED),
            js::number_to_string(DEFAULT_MAIN_LENGTH),
        );
        div()
            .id("track-status-legend")
            .aria_label("Track Status")
            .flex()
            .flex_col()
            .child(div().my_2().h(px(1.)).bg(theme.border))
            .child(
                div()
                    .mb_1()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Track Status"),
            )
            .child(
                div()
                    .mb_1p5()
                    .text_size(px(10.))
                    .text_color(theme.muted_foreground)
                    .child(description),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_size(px(10.))
                    .text_color(theme.muted_foreground)
                    .children(rows.into_iter().map(|(colour, label, meaning)| {
                        let swatch = div()
                            .size(px(10.))
                            .flex_shrink_0()
                            .rounded_sm()
                            .border_1()
                            .border_color(theme.border)
                            .when_some(colour, |el, hex| el.bg(rgb(hex)));
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(swatch)
                            .child(div().text_color(theme.foreground).child(label))
                            .child(format!("\u{2014} {meaning}"))
                    })),
            )
            .test_support()
    }

    fn section_editor(
        &self,
        start: Cell,
        end: Cell,
        metrics: &SectionMetrics,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let heatmap_on = self.editor.read(cx).heatmap.is_some();
        let summary = format!(
            "{} selected \u{2014} total {} m",
            plural(metrics.count, "track"),
            js::number_to_string(metrics.total_length),
        );
        let range = format!(
            "Start ({}, {}) \u{2192} End ({}, {})",
            start.gx, start.gy, end.gx, end.gy
        );
        let defaults = small("section-defaults")
            .outline()
            .label("Defaults")
            .tooltip("Defaults")
            .on_click(cx.listener(|this, _, window, cx| this.restore_section(window, cx)));
        let cancel_keys = ShortcutId::Escape.shortcut().display(platform::IS_MAC);
        let cancel = keyed_badge("section-cancel", "Cancel", cancel_keys, cx)
            .outline()
            .on_click(cx.listener(|this, _, window, cx| this.cancel_section(window, cx)));
        let apply_keys = if platform::IS_MAC {
            "\u{21b5}".to_owned()
        } else {
            "Enter".to_owned()
        };
        let apply = keyed_badge("section-apply", "Apply", apply_keys, cx)
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx)));

        div()
            .id("section-editor")
            .aria_label("Section Editor")
            .mt_3()
            .pt_2()
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .child(
                div()
                    .mb_2()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Section Editor"),
            )
            .child(
                div()
                    .mb_2()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .text_color(theme.muted_foreground)
                    .child(line("section-summary", summary).test_support())
                    .child(line("section-range", range).test_support()),
            )
            .child(self.fields.clone())
            .child(self.unit_converter(cx))
            .children((!heatmap_on).then(|| Self::track_status_legend(cx)))
            .child(
                div()
                    .mt_3()
                    .flex()
                    .gap_1p5()
                    .child(defaults)
                    .child(cancel)
                    .child(apply),
            )
            .test_support()
    }

    fn restore_all_section(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        div()
            .mt_3()
            .pt_3()
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .items_start()
            .child(
                div()
                    .mb_1p5()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Whole railway"),
            )
            .child(
                small("restore-all-defaults")
                    .outline()
                    .label(RESTORE_ALL_CONFIRM)
                    .tooltip(RESTORE_ALL_CONFIRM)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_restore_dialog(window, cx)),
                    ),
            )
    }

    fn restore_all_dialog(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let cancel = Button::new("restore-all-cancel")
            .outline()
            .small()
            .label("Cancel")
            .track_focus(&self.dialog_cancel)
            .on_click(cx.listener(|this, _, window, cx| this.close_restore_dialog(window, cx)));
        let confirm = Button::new("restore-all-confirm")
            .danger()
            .small()
            .label(RESTORE_ALL_CONFIRM)
            .track_focus(&self.dialog_confirm)
            .on_click(cx.listener(|this, _, window, cx| this.confirm_restore_all(window, cx)));

        let card = div()
            .id("restore-all-dialog")
            .role(Role::Dialog)
            .aria_label(RESTORE_ALL_TITLE)
            .occlude()
            .w(DIALOG_WIDTH)
            .max_w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_xs()
            .shadow_lg()
            .on_action(cx.listener(Self::on_dialog_run))
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::BOLD)
                    .child(RESTORE_ALL_TITLE),
            )
            .child(
                div()
                    .id("restore-all-description")
                    .aria_label(RESTORE_ALL_DESCRIPTION)
                    .line_height(relative(1.6))
                    .text_color(theme.muted_foreground)
                    .child(RESTORE_ALL_DESCRIPTION)
                    .test_support(),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(confirm),
            )
            .test_support()
            .focus_trap("restore-all-dialog", &self.dialog_focus);

        div()
            .id("restore-all-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .bg(black().opacity(0.4))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.prevent_default();
                    this.close_restore_dialog(window, cx);
                }),
            )
            .child(card)
            .into_any_element()
    }
}

fn parse_non_negative(raw: &str) -> Option<f64> {
    let text = js::trim(raw);
    if text.is_empty() {
        return Some(0.0);
    }
    text.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn parse_section_edit_payload(
    values: &TrackValues,
    track_count: usize,
    has_secondary: bool,
) -> Option<SectionEdit> {
    let (main_speed, main_total) = parse_positive_pair(&values.main_speed, &values.main_length)?;
    if track_count == 0 {
        return None;
    }
    // why: a short total over many tracks rounds to 0, and no track may be 0 m long.
    let main_length = js::max(1.0, js::round(main_total / track_count as f64));
    let secondary = has_secondary
        .then(|| parse_positive_pair(&values.secondary_speed, &values.secondary_length))
        .flatten();
    Some(SectionEdit {
        main_speed,
        main_length,
        secondary_speed: secondary.map(|pair| pair.0),
        secondary_length: secondary.map(|pair| pair.1),
    })
}

fn small(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .xsmall()
        .h_6()
        .px_2()
        .rounded(ButtonRounded::None)
}

fn keyed_badge(id: &'static str, label: &'static str, keys: String, cx: &App) -> Button {
    let badge = div()
        .px_1()
        .rounded_sm()
        .bg(cx.theme().muted)
        .text_color(cx.theme().muted_foreground)
        .text_size(px(10.))
        .child(keys.clone());
    small(id)
        .accessibility_label(label)
        .tooltip(format!("{label} ({keys})"))
        .child(label)
        .child(badge)
}

fn line(id: &'static str, text: String) -> Stateful<Div> {
    div().id(id).aria_label(text.clone()).child(text)
}

impl Render for SectionPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.read(cx);
        let shown = editor.tool() == Tool::Section || !editor.section.cells.is_empty();
        if !shown {
            return Empty.into_any_element();
        }
        let section = match (editor.section.start, editor.section.end) {
            (Some(start), Some(end)) => {
                Self::section_metrics(editor).map(|metrics| (start, end, metrics))
            }
            _ => None,
        };
        let theme = cx.theme();
        let panel = div()
            .id("section-panel")
            .aria_label("Section")
            .occlude()
            .flex_initial()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p_3()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background.opacity(0.95))
            .shadow_sm()
            .text_xs()
            .child(self.heatmap_controls(cx))
            .children(
                section
                    .as_ref()
                    .map(|(start, end, metrics)| self.section_editor(*start, *end, metrics, cx)),
            )
            .child(self.restore_all_section(cx))
            .test_support();

        let container = div()
            .absolute()
            .right_4()
            .top_16()
            .bottom_16()
            .w(WIDTH)
            .flex()
            .flex_col()
            .child(panel);

        if self.confirming_restore_all {
            div()
                .absolute()
                .inset_0()
                .child(container)
                .child(self.restore_all_dialog(cx))
                .into_any_element()
        } else {
            container.into_any_element()
        }
    }
}
