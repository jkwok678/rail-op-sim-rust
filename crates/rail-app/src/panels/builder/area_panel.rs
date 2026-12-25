//! What can be done with a selected area or a held piece.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonRounded, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::{AreaValues, MapArea},
    track::{SignalAspect, Turn},
};
use rail_editor::{Editor, pieces::PieceKind, tools::select::Held};
use rail_session::{documents::connection_problem, plural::plural, shortcuts::ShortcutId};

use super::{
    piece_list::{PieceAction, PieceList},
    value_fields::{FieldEvent, NumberField, parse_positive_or_blank},
};
use crate::{map_view::MapView, platform, shell::AppModel};

const WIDTH: Pixels = px(320.);
const FORM_TITLE: &str = "Speed and length for each track";

/// The list of pieces that fill the area.
#[derive(Debug, Clone, Copy)]
struct Fill {
    kind: Option<PieceKind>,
    aspect: SignalAspect,
    nothing_placed: bool,
}

impl Default for Fill {
    fn default() -> Self {
        Self {
            kind: None,
            aspect: SignalAspect::FourAspect,
            nothing_placed: false,
        }
    }
}

pub struct AreaPanel {
    app: Entity<AppModel>,
    editor: Entity<Editor>,
    speed: Entity<NumberField>,
    length: Entity<NumberField>,
    /// The area the numbers were typed for.
    typed_for: Option<MapArea>,
    refused: bool,
    /// why: compared with the area it was opened for, so drawing another area closes the list.
    filling: Option<(MapArea, Fill)>,
    scroll: ScrollHandle,
    fill_scroll: ScrollHandle,
    _observe: Vec<Subscription>,
}

impl AreaPanel {
    pub fn new(
        app: Entity<AppModel>,
        _map: Entity<MapView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = app.read(cx).editor().clone();
        let speed = cx.new(|cx| {
            NumberField::new("area-speed", "Speed (km/h)", Some("No change"), window, cx)
        });
        let length = cx.new(|cx| {
            NumberField::new(
                "area-length",
                "Length per track (m)",
                Some("No change"),
                window,
                cx,
            )
        });
        let mut observe = vec![
            cx.observe_in(&editor, window, |this, _, window, cx| {
                this.follow(window, cx);
                cx.notify();
            }),
            cx.observe(&app, |_, _, cx| cx.notify()),
        ];
        for field in [&speed, &length] {
            observe.push(cx.subscribe_in(
                field,
                window,
                |this, _, event: &FieldEvent, window, cx| match event {
                    FieldEvent::Submit => this.apply(window, cx),
                    FieldEvent::Changed => cx.notify(),
                },
            ));
        }
        Self {
            app,
            editor,
            speed,
            length,
            typed_for: None,
            refused: false,
            filling: None,
            scroll: ScrollHandle::new(),
            fill_scroll: ScrollHandle::new(),
            _observe: observe,
        }
    }

    /// Forgets what was typed and chosen for an area that is no longer the one selected.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let held = editor.held.is_some();
        let area = editor.selected_area.filter(|_| !held);
        if held && let Some((_, fill)) = &mut self.filling {
            *fill = Fill::default();
        }
        // why: numbers typed for one area must not be applied to the next.
        if self.typed_for != area {
            self.typed_for = area;
            self.blank(window, cx);
        }
        if !held && self.filling.is_some_and(|(of, _)| Some(of) != area) {
            self.filling = None;
        }
    }

    fn blank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused = false;
        for field in [&self.speed, &self.length] {
            field.update(cx, |field, cx| {
                field.set_value("", window, cx);
                field.set_show_invalid(false, cx);
            });
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let speed = parse_positive_or_blank(&self.speed.read(cx).value(cx));
        let length = parse_positive_or_blank(&self.length.read(cx).value(cx));
        let (Some(speed), Some(length)) = (speed, length) else {
            self.refused = true;
            for field in [&self.speed, &self.length] {
                field.update(cx, |field, cx| field.set_show_invalid(true, cx));
            }
            cx.notify();
            return;
        };
        self.edit(cx, |editor| {
            editor.apply_area_values(AreaValues { speed, length });
        });
        self.blank(window, cx);
        cx.notify();
    }

    fn edit<R>(&self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Editor) -> R) -> R {
        self.editor.update(cx, |editor, cx| {
            cx.notify();
            edit(editor)
        })
    }

    fn turn(&mut self, turn: Turn, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let was_held = editor.held.is_some();
        // why: a quarter turn of an area that is not square covers cells outside it, so the area
        // is cut, which puts it on the clipboard as cutting does, and turned in the hand.
        let cut = !was_held
            && matches!(turn, Turn::Left | Turn::Right)
            && editor
                .selected_area
                .is_some_and(|a| a.right - a.left != a.top - a.bottom);
        if cut {
            self.app.update(cx, AppModel::cut);
        }
        let in_hand = self.editor.read(cx).held.is_some();
        if cut && !in_hand {
            return;
        }
        self.edit(cx, |editor| editor.turn_selection(turn));
        if in_hand && let Some(piece) = self.editor.read(cx).copied_piece().cloned() {
            self.app.update(cx, |app, cx| app.rewrite_piece(&piece, cx));
        }
    }

    fn turns(&self, cx: &mut Context<Self>) -> Div {
        let buttons = Turn::ALL.iter().map(|&turn| {
            let label = match turn {
                Turn::Mirror => "Mirror",
                Turn::Flip => "Flip",
                Turn::Left => "Rotate left",
                Turn::Right => "Rotate right",
                Turn::Half => "Rotate 180\u{b0}",
            };
            small(SharedString::from(format!("turn-{turn}")))
                .outline()
                .label(label)
                .tooltip(label)
                .on_click(cx.listener(move |this, _, _, cx| this.turn(turn, cx)))
        });
        div().flex().flex_wrap().gap_1p5().mt_3().children(buttons)
    }

    fn held_body(&self, held: &Held, cx: &mut Context<Self>) -> (&'static str, Div) {
        let title = if held.original.is_some() {
            "Moving an area"
        } else {
            "Placing a copy"
        };
        let size = format!("{} \u{d7} {} cells", held.piece.width, held.piece.height);
        let replaced = format!("{} will be replaced", plural(held.replaced, "piece"));
        let warn = held.replaced > 0;
        let turns = self.turns(cx);
        let theme = cx.theme();
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .text_color(theme.muted_foreground)
                    .child(line("area-size", size).test_support())
                    .child(
                        line("area-replaced", replaced)
                            .when(warn, |line| line.text_color(theme.danger))
                            .test_support(),
                    ),
            )
            .child(turns)
            .child(
                line(
                    "area-how",
                    "Click the map to place it. Press Escape to cancel.".to_owned(),
                )
                .mt_3()
                .test_support(),
            );
        (title, body)
    }

    fn area_body(&mut self, area: MapArea, cx: &mut Context<Self>) -> Div {
        let count = self
            .editor
            .read(cx)
            .map()
            .tracks()
            .filter(|(_, track)| area.contains(f64::from(track.x), f64::from(track.y)))
            .count();
        let size = format!(
            "{} \u{d7} {} cells",
            i64::from(area.right) - i64::from(area.left) + 1,
            i64::from(area.top) - i64::from(area.bottom) + 1,
        );
        let fill = self.filling.map(|(_, fill)| fill);
        let cut = keyed("area-cut", "Cut", ShortcutId::Cut, cx)
            .outline()
            .on_click(cx.listener(|this, _, _, cx| this.app.update(cx, AppModel::cut)));
        let copy = keyed("area-copy", "Copy", ShortcutId::Copy, cx)
            .outline()
            .on_click(cx.listener(|this, _, _, cx| this.app.update(cx, AppModel::copy)));
        let fill_button = small("area-fill")
            .outline()
            .label("Fill")
            .tooltip("Fill")
            .aria_expanded(fill.is_some())
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.filling.take().is_none() {
                    this.filling = Some((area, Fill::default()));
                    this.blank(window, cx);
                }
                cx.notify();
            }));
        let delete = keyed("area-delete", "Delete", ShortcutId::DeleteElement, cx)
            .danger()
            .on_click(cx.listener(|this, _, _, cx| this.edit(cx, Editor::delete_selection)));
        let turns = self.turns(cx);
        // why: one at a time, so the panel stays short enough for a small screen.
        let below = match fill {
            Some(fill) => self.fill_list(fill, cx),
            None => self.track_form(cx),
        };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .mb_2()
                    .text_color(cx.theme().muted_foreground)
                    .child(line("area-size", size).test_support())
                    .child(line("area-count", plural(count, "track piece")).test_support()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .mt_3()
                    .child(cut)
                    .child(copy)
                    .child(fill_button)
                    .child(delete),
            )
            .child(turns)
            .child(below)
    }

    fn fill_action(&mut self, action: PieceAction, cx: &mut Context<Self>) {
        let Some((_, fill)) = &mut self.filling else {
            return;
        };
        match action {
            PieceAction::Kind(kind) => fill.kind = kind,
            PieceAction::Aspect(aspect) => fill.aspect = aspect,
            PieceAction::Close => self.filling = None,
            PieceAction::Piece(piece) => {
                // why: a signal chosen here takes the aspect chosen here.
                let piece = match piece {
                    rail_editor::pieces::Piece::Track(subtype, _) => {
                        rail_editor::pieces::Piece::Track(subtype, fill.aspect)
                    }
                    other => other,
                };
                let placed = self.edit(cx, |editor| editor.fill_selection(piece));
                if let Some((_, fill)) = &mut self.filling {
                    fill.nothing_placed = !placed;
                }
            }
        }
        cx.notify();
    }

    fn fill_list(&mut self, fill: Fill, cx: &mut Context<Self>) -> Div {
        let panel = cx.weak_entity();
        let list = PieceList::new(
            "Fill with",
            fill.kind,
            fill.aspect,
            self.app.read(cx).settings().signals_on_right,
            move |action, _, cx| {
                // why: fails only once the window has gone.
                let _ = panel.update(cx, |this, cx| this.fill_action(action, cx));
            },
        )
        // why: as in RailOS, an area is never filled with crossings.
        .without(PieceKind::LevelCrossing);
        let theme = cx.theme();
        let refused = fill.nothing_placed.then(|| {
            alert(
                "area-no-room",
                "There is no room for that piece in this area.",
                theme.danger,
            )
        });
        div()
            .flex()
            .flex_col()
            .mt_3()
            .pt_3()
            .border_t_1()
            .border_color(theme.border)
            .children(refused)
            .child(
                div()
                    .id("area-fill-list")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .track_scroll(&self.fill_scroll)
                    .child(list),
            )
    }

    fn track_form(&self, cx: &mut Context<Self>) -> Div {
        let editor = self.editor.read(cx);
        let problem = connection_problem(editor.map(), editor.report());
        let apply = small("area-apply")
            .primary()
            .label("Apply")
            .tooltip("Apply")
            .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx)));
        let both = small("area-both")
            .outline()
            .label("Allow both directions")
            .tooltip("Allow both directions")
            .disabled(problem.is_some())
            .on_click(cx.listener(|this, _, _, cx| {
                this.edit(cx, Editor::allow_both_directions);
            }));
        let theme = cx.theme();
        let section = || {
            div()
                .flex()
                .flex_col()
                .items_start()
                .mt_3()
                .pt_3()
                .border_t_1()
                .border_color(theme.border)
        };
        let refused = self.refused.then(|| {
            alert(
                "area-refused",
                "Speed and length must be more than 0, or blank for no change.",
                theme.danger,
            )
        });
        div()
            .flex()
            .flex_col()
            .child(
                section()
                    .child(
                        div()
                            .mb_2()
                            .font_weight(FontWeight::MEDIUM)
                            .child(FORM_TITLE),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_end()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(self.speed.clone()))
                            .child(div().flex_1().min_w_0().child(self.length.clone())),
                    )
                    .children(refused)
                    .child(apply),
            )
            .child(section().child(both).children(problem.map(|problem| {
                line("area-both-problem", format!("Not yet: {problem}"))
                    .mt_1()
                    .text_color(theme.muted_foreground)
                    .test_support()
            })))
    }
}

/// The web app's smallest button, with square corners.
fn small(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .xsmall()
        .h_6()
        .px_2()
        .rounded(ButtonRounded::None)
}

/// A button with its key beside its name.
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

/// Words a screen reader and a test can find.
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

impl Render for AreaPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.editor.read(cx);
        let held = editor.held.clone();
        let area = editor.selected_area;
        let (title, body) = if let Some(held) = held {
            self.held_body(&held, cx)
        } else if let Some(area) = area {
            ("Selected area", self.area_body(area, cx))
        } else {
            return Empty.into_any_element();
        };
        let theme = cx.theme();
        let panel = div()
            .id("area-panel")
            .aria_label(title)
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
            .child(div().mb_2().font_weight(FontWeight::MEDIUM).child(title))
            .child(body)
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
