//! The speed, length, aspect and name of one element.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonRounded, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    prelude::*,
    *,
};
use rail_core::{
    js,
    map::RailMap,
    timetable::Cell,
    track::{SignalAspect, TrackKind},
};
use rail_editor::{
    Editor,
    naming::NameableKind,
    tools::{
        section::SectionEdit,
        select::{ElementEdit, describe_element},
    },
};
use rail_session::{
    shortcuts::ShortcutId,
    track_info::{build_track_info, direction_label, track_title},
};

use super::{
    piece_list::AspectPicker,
    value_fields::{FieldEvent, TrackValueFields, TrackValues, parse_positive_pair},
};
use crate::{map_view::MapView, platform, shell::AppModel};

const WIDTH: Pixels = px(320.);
const REFUSED_MESSAGE: &str = "Speed and length must be more than 0.";

fn name_label(kind: NameableKind) -> &'static str {
    match kind {
        NameableKind::NamedLocation => "Location Name",
        NameableKind::Concourse => "Concourse Name",
        NameableKind::Platform => "Platform Name",
        NameableKind::BridgeUnderpass => "Bridge / Underpass Name",
    }
}

/// What the panel last synced its draft fields from.
#[derive(Debug, Clone, PartialEq)]
struct ElementSnapshot {
    cell: Cell,
    revision: u64,
    title: String,
    direction_label: Option<String>,
    name_kind: Option<NameableKind>,
    name_text: String,
    has_track: bool,
    has_secondary: bool,
    values: TrackValues,
    /// Raw aspect value stored on a signal track, if any.
    track_aspect: Option<i32>,
}

fn snapshot_of(map: &RailMap, cell: Cell, revision: u64) -> Option<ElementSnapshot> {
    let described = describe_element(map, cell)?;
    let track = described.track.and_then(|id| map.track(id));
    let (title, direction, has_track, has_secondary, values, track_aspect) = match track {
        Some(track) => {
            let info = build_track_info(track);
            let has_secondary = info.secondary_speed.is_some();
            let values = TrackValues {
                main_speed: js::number_to_string(info.main_speed),
                main_length: js::number_to_string(info.main_length),
                secondary_speed: info
                    .secondary_speed
                    .map_or_else(String::new, js::number_to_string),
                secondary_length: info
                    .secondary_length
                    .map_or_else(String::new, js::number_to_string),
            };
            let track_aspect = (track.kind() == TrackKind::Signal)
                .then(|| track.aspect())
                .flatten();
            (
                track_title(&info),
                Some(direction_label(track)),
                true,
                has_secondary,
                values,
                track_aspect,
            )
        }
        None => (
            described.place?.to_owned(),
            None,
            false,
            false,
            TrackValues::default(),
            None,
        ),
    };
    let (name_kind, name_text) = match described.name {
        Some((kind, text)) => (Some(kind), text),
        None => (None, String::new()),
    };
    Some(ElementSnapshot {
        cell,
        revision,
        title,
        direction_label: direction,
        name_kind,
        name_text,
        has_track,
        has_secondary,
        values,
        track_aspect,
    })
}

/// Returns `None` when a number is invalid so nothing is applied rather than only the valid half.
fn parse_speed_and_length(
    snapshot: &ElementSnapshot,
    values: &TrackValues,
) -> Option<Option<SectionEdit>> {
    if !snapshot.has_track {
        return Some(None);
    }
    let (main_speed, main_length) = parse_positive_pair(&values.main_speed, &values.main_length)?;
    if !snapshot.has_secondary {
        return Some(Some(SectionEdit {
            main_speed,
            main_length,
            secondary_speed: None,
            secondary_length: None,
        }));
    }
    let (secondary_speed, secondary_length) =
        parse_positive_pair(&values.secondary_speed, &values.secondary_length)?;
    Some(Some(SectionEdit {
        main_speed,
        main_length,
        secondary_speed: Some(secondary_speed),
        secondary_length: Some(secondary_length),
    }))
}

pub struct ElementPanel {
    editor: Entity<Editor>,
    name_input: Entity<InputState>,
    values: Entity<TrackValueFields>,
    synced: Option<ElementSnapshot>,
    /// why: None until one is picked, so an odd aspect from a hand-edited save is left alone.
    aspect_picked: Option<SignalAspect>,
    refused: bool,
    focus: FocusHandle,
    /// Focus saved when the panel opened, restored when it closes so shortcuts keep working.
    before: Option<FocusHandle>,
    scroll: ScrollHandle,
    _observe: Vec<Subscription>,
}

impl ElementPanel {
    pub fn new(
        app: Entity<AppModel>,
        _map: Entity<MapView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = app.read(cx).editor().clone();
        let name_input = cx.new(|cx| InputState::new(window, cx));
        let values = cx.new(|cx| TrackValueFields::new("element", "Main Length (m)", window, cx));
        let observe = vec![
            cx.observe_in(&editor, window, |this, _, window, cx| {
                this.follow(window, cx);
                cx.notify();
            }),
            cx.subscribe_in(
                &name_input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.apply(window, cx),
                    InputEvent::Change | InputEvent::Focus | InputEvent::Blur => {}
                },
            ),
            cx.subscribe_in(
                &values,
                window,
                |this, _, event: &FieldEvent, window, cx| match event {
                    FieldEvent::Submit => this.apply(window, cx),
                    FieldEvent::Changed => cx.notify(),
                },
            ),
        ];
        let mut panel = Self {
            editor,
            name_input,
            values,
            synced: None,
            aspect_picked: None,
            refused: false,
            focus: cx.focus_handle(),
            before: None,
            scroll: ScrollHandle::new(),
            _observe: observe,
        };
        panel.follow(window, cx);
        panel
    }

    /// Re-syncs draft fields whenever the selected cell, map revision, or element contents change.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = {
            let editor = self.editor.read(cx);
            if editor.held.is_some() {
                None
            } else {
                editor
                    .selected_element
                    .and_then(|cell| snapshot_of(editor.map(), cell, editor.revision()))
            }
        };
        if self.synced == next {
            return;
        }
        let had = self.synced.take();
        if had.is_none() && next.is_some() {
            self.before = window.focused(cx);
        }
        // why: an undo or another click changes the element under an open panel, and the old numbers must not be applied to it.
        self.aspect_picked = None;
        self.refused = false;
        match next {
            Some(snapshot) => {
                let name = snapshot.name_text.clone();
                let values = snapshot.values.clone();
                let has_secondary = snapshot.has_secondary;
                self.name_input
                    .update(cx, |input, cx| input.set_value(name, window, cx));
                self.values.update(cx, |fields, cx| {
                    fields.set(&values, has_secondary, window, cx);
                    fields.set_show_invalid(false, cx);
                });
                self.synced = Some(snapshot);
            }
            None => {
                // why: only reclaim focus if it was still inside this panel (or lost), so clicking another control keeps its focus.
                let ours = window.focused(cx).is_none() || self.focus.contains_focused(window, cx);
                if let Some(before) = self.before.take().filter(|_| ours) {
                    before.focus(window, cx);
                }
                self.values.update(cx, |fields, cx| {
                    fields.set_show_invalid(false, cx);
                });
            }
        }
    }

    fn apply(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = self.synced.clone() else {
            return;
        };
        let values = self.values.read(cx).values(cx);
        let Some(speed_and_length) = parse_speed_and_length(&snapshot, &values) else {
            self.refused = true;
            self.values
                .update(cx, |fields, cx| fields.set_show_invalid(true, cx));
            cx.notify();
            return;
        };
        self.refused = false;
        self.values
            .update(cx, |fields, cx| fields.set_show_invalid(false, cx));
        let name = snapshot
            .name_kind
            .map(|_| self.name_input.read(cx).value().to_string());
        let edit = ElementEdit {
            speed_and_length,
            name,
            aspect: self.aspect_picked,
        };
        self.editor.update(cx, |editor, cx| {
            editor.apply_element_edit(edit);
            cx.notify();
        });
        cx.notify();
    }

    fn close(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.selected_element = None;
            cx.notify();
        });
    }

    fn delete(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.delete_selection();
            cx.notify();
        });
    }
}

fn small(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .xsmall()
        .h_6()
        .px_2()
        .rounded(ButtonRounded::None)
}

fn keyed(id: &'static str, label: &'static str, key: ShortcutId, cx: &App) -> Button {
    let keys = key.shortcut().display(platform::IS_MAC);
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

fn alert(id: &'static str, text: &'static str, colour: Hsla) -> impl IntoElement {
    div()
        .id(id)
        .aria_label(text)
        .mb_2()
        .text_color(colour)
        .child(text)
        .test_support()
}

impl Render for ElementPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(snapshot) = self.synced.clone() else {
            return Empty.into_any_element();
        };
        let theme = cx.theme();
        let name_field = snapshot.name_kind.map(|kind| {
            let label = name_label(kind);
            div()
                .id("element-name")
                .aria_label(label)
                .w_full()
                .flex()
                .flex_col()
                .gap_1()
                .pb_2()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.name_input
                            .update(cx, |input, cx| input.focus(window, cx));
                    }),
                )
                .child(div().text_color(theme.muted_foreground).child(label))
                .child(
                    Input::new(&self.name_input)
                        .aria_label(label)
                        .rounded_none()
                        .text_xs(),
                )
                .test_support()
        });

        let aspect_picker = snapshot.track_aspect.map(|raw| {
            let shown = self.aspect_picked.or_else(|| SignalAspect::from_value(raw));
            let panel = cx.weak_entity();
            div()
                .mb_2()
                .child(AspectPicker::new(shown, move |aspect, _, cx| {
                    // why: fails only once the window has gone.
                    let _ = panel.update(cx, |this, cx| {
                        this.aspect_picked = Some(aspect);
                        cx.notify();
                    });
                }))
        });

        let refused = self
            .refused
            .then(|| alert("element-refused", REFUSED_MESSAGE, theme.danger));

        let can_apply = snapshot.has_track || snapshot.name_kind.is_some();
        let close = keyed("element-close", "Close", ShortcutId::Escape, cx)
            .outline()
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
        let apply = can_apply.then(|| {
            small("element-apply")
                .primary()
                .label("Apply")
                .tooltip("Apply")
                .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx)))
        });
        let delete = keyed("element-delete", "Delete", ShortcutId::DeleteElement, cx)
            .danger()
            .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx)));

        let panel = div()
            .id("element-panel")
            .aria_label("Selected element")
            .track_focus(&self.focus)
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
            .child(
                div()
                    .id("element-title")
                    .aria_label(snapshot.title.clone())
                    .mb_2()
                    .font_weight(FontWeight::MEDIUM)
                    .child(snapshot.title)
                    .test_support(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .mb_2()
                    .text_color(theme.muted_foreground)
                    .child(
                        line(
                            "element-position",
                            format!("Position ({}, {})", snapshot.cell.gx, snapshot.cell.gy),
                        )
                        .test_support(),
                    )
                    .children(snapshot.direction_label.map(|direction| {
                        line("element-direction", format!("Direction: {direction}")).test_support()
                    })),
            )
            .children(name_field)
            .when(snapshot.has_track, |panel| panel.child(self.values.clone()))
            .children(aspect_picker)
            .children(refused)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .mt_3()
                    .child(close)
                    .children(apply)
                    .child(delete),
            )
            .test_support();

        // why: ends above the zoom bar, and only the panel itself takes the pointer.
        div()
            .absolute()
            .right_4()
            .top_16()
            .bottom_16()
            .w(WIDTH)
            .flex()
            .flex_col()
            .child(panel)
            .into_any_element()
    }
}
