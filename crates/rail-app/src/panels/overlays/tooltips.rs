//! What is said about whatever is under the pointer.

use gpui_kit::{component::ActiveTheme as _, prelude::*, *};
use rail_session::{
    exit_info::{HEADING, NONE_DUE, NextTrain},
    hover::{HoverSwitches, hover_at},
    track_info::{TrackInfo, track_title},
    train_info::{HoveredTrainInfo, SIGNALLER_CONTROL_LINE},
};
use rail_sim::types::TrainTimetableState;

use super::lights::Layer;
use crate::fonts;

/// How far right and above the pointer a tooltip starts.
const ACROSS: f32 = 14.0;
const UP: f32 = 14.0;
/// why: a failure's sits higher, above the pointer, where the others hang below it.
const FAILURE_UP: f32 = 18.0;

impl Layer {
    pub(super) fn follow(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        if self.hover.is_some() && self.pointer != pointer {
            self.pointer = pointer;
            // why: a map with nothing to say under the pointer is not redrawn as it moves.
            if self.said(cx).is_some() {
                cx.notify();
            }
        }
    }

    /// What there is to say, or `None` if nothing.
    fn said(&self, cx: &App) -> Option<rail_session::hover::Hover> {
        let hover = self.hover?;
        let session = self.session.read(cx);
        // why: a box on top takes the pointer from the map.
        if session.operate_dialog_open() || session.train_menu.is_some() {
            return None;
        }
        let app = self.app.read(cx);
        let settings = app.settings();
        let said = hover_at(
            &app.railway()?.map,
            session.view.as_deref(),
            &session.timetables,
            HoverSwitches {
                track_info: settings.show_track_info,
                train_info: settings.show_train_info,
                train_timetable: settings.show_train_timetable,
            },
            hover.cell.gx,
            hover.cell.gy,
        );
        (said != rail_session::hover::Hover::default()).then_some(said)
    }

    pub(super) fn tooltips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (Some(said), Some(hover)) = (self.said(cx), self.hover) else {
            return Vec::new();
        };
        let map = self.map.read(cx).bounds();
        let below = below(self.pointer);
        let place = |side, at, body| place(side, at, map, body);
        let mut shown = Vec::new();
        if let Some(info) = &said.track {
            let body = track(info, hover.cell.gx, hover.cell.gy, cx);
            shown.push(place(Side::Below, below, body));
        }
        if let Some(info) = &said.train {
            shown.push(place(Side::Below, below, train(info, cx)));
        }
        if let Some(next) = &said.exit {
            shown.push(place(Side::Below, below, exit(next.as_ref(), cx)));
        }
        if let Some(text) = said.failure {
            let above = self.pointer + point(px(ACROSS), px(-FAILURE_UP));
            let body = tooltip("failure-info-tooltip", text.clone(), cx).child(text);
            shown.push(place(Side::Above, above, body));
        }
        shown
    }
}

/// The web app's tooltips are inked the other way round from the page.
fn tooltip(id: &'static str, label: String, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Tooltip)
        .aria_label(SharedString::from(label))
        .flex()
        .flex_col()
        .px_2()
        .py_1()
        .bg(cx.theme().foreground)
        .text_color(cx.theme().background)
        .text_size(px(11.))
        .line_height(relative(1.25))
}

fn faded(text: impl Into<SharedString>) -> Div {
    div().opacity(0.8).child(text.into())
}

fn strong(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::MEDIUM).child(text.into())
}

pub(super) fn track(info: &TrackInfo, gx: i32, gy: i32, cx: &App) -> Stateful<Div> {
    let (title, main) = (track_title(info), info.main_line(gx, gy));
    let secondary = info.secondary_line();
    let mut label = format!("{title}\n{main}");
    if let Some(secondary) = &secondary {
        label.push('\n');
        label.push_str(secondary);
    }
    tooltip("track-info-tooltip", label, cx)
        .child(strong(title))
        .child(faded(main))
        .children(secondary.map(faded))
}

fn exit(next: Option<&NextTrain>, cx: &App) -> Stateful<Div> {
    let label = match next {
        Some(next) => format!("{HEADING}\n{}\n{}", next.title(), next.status_label),
        None => format!("{HEADING}\n{NONE_DUE}"),
    };
    let body = tooltip("exit-info-tooltip", label, cx).child(div().opacity(0.6).child(HEADING));
    match next {
        Some(next) => body
            .child(strong(next.title()))
            .child(faded(next.status_label.clone())),
        None => body.child(faded(NONE_DUE)),
    }
}

fn train(info: &HoveredTrainInfo, cx: &App) -> Stateful<Div> {
    let (title, status) = (info.title(), info.status_line());
    let signaller = info.signaller_control.then_some(SIGNALLER_CONTROL_LINE);
    let (delay, note) = (info.random_delay_line(), info.note_line());
    let rows = info.timetable.as_deref().unwrap_or_default();
    let mut label = vec![title.clone()];
    label.extend(status.clone());
    label.extend(signaller.map(str::to_owned));
    label.extend(delay.clone());
    label.extend(note.clone());
    label.extend(rows.iter().map(|entry| {
        let time = entry.row.time.as_deref().unwrap_or("\u{2014}");
        format!("{time} {}", entry.row.label)
    }));
    // why: the tooltip is light on the dark theme, where the web app's pale amber and sky cannot be read.
    let (amber, sky) = if cx.theme().is_dark() {
        (rgb(0xbb4d00), rgb(0x0069a8))
    } else {
        (rgb(0xffd230), rgb(0x74d4ff))
    };
    let lines = rows.iter().map(|entry| {
        let line = div()
            .flex()
            .gap_2()
            .child(
                div().flex_shrink_0().child(
                    entry
                        .row
                        .time
                        .clone()
                        .unwrap_or_else(|| "\u{2014}".to_owned()),
                ),
            )
            .child(div().child(entry.row.label.clone()));
        match entry.state {
            TrainTimetableState::Done => line.opacity(0.5).line_through(),
            TrainTimetableState::Next => line.font_weight(FontWeight::SEMIBOLD),
            TrainTimetableState::Upcoming => line.opacity(0.8),
        }
    });
    let list = (!rows.is_empty()).then(|| {
        div()
            .mt_1()
            .pt_1()
            .border_t_1()
            .border_color(cx.theme().background.opacity(0.2))
            .flex()
            .flex_col()
            .gap_0p5()
            .font_family(fonts::HEADCODE_FAMILY)
            .text_size(px(10.))
            .children(lines)
    });
    tooltip("train-info-tooltip", label.join("\n"), cx)
        .child(strong(title))
        .children(status.map(faded))
        .children(signaller.map(|line| div().text_color(amber).child(line)))
        .children(delay.map(|line| div().child(line)))
        .children(note.map(|line| div().text_color(sky).child(line)))
        .children(list)
}

#[derive(Clone, Copy)]
pub(super) enum Side {
    /// The tooltip's top is at the point.
    Below,
    /// Its bottom is.
    Above,
}

/// Lays its child out at a point, moved as little as keeps it inside `limits`.
struct Within {
    at: Point<Pixels>,
    side: Side,
    limits: Bounds<Pixels>,
    child: AnyElement,
}

/// A tooltip at `at`, kept inside `map`.
pub(super) fn place(
    side: Side,
    at: Point<Pixels>,
    map: Bounds<Pixels>,
    body: Stateful<Div>,
) -> AnyElement {
    let child = body.max_w(map.size.width).test_support().into_any_element();
    let kept = Within {
        at,
        side,
        limits: map,
        child,
    };
    deferred(kept).with_priority(1).into_any_element()
}

/// Where the tooltips that hang below the pointer start.
pub(super) fn below(pointer: Point<Pixels>) -> Point<Pixels> {
    pointer + point(px(ACROSS), px(-UP))
}

impl Element for Within {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        let child = self.child.request_layout(window, cx);
        let style = Style {
            position: Position::Absolute,
            display: Display::Flex,
            ..Style::default()
        };
        (window.request_layout(style, [child], cx), child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let size = window.layout_bounds(*child).size;
        let top = match self.side {
            Side::Below => self.at.y,
            Side::Above => self.at.y - size.height,
        };
        let limits = self.limits;
        // why: the near edge wins for one too big to fit.
        let origin = point(
            self.at
                .x
                .min(limits.right() - size.width)
                .max(limits.left()),
            top.min(limits.bottom() - size.height).max(limits.top()),
        );
        let offset = origin - bounds.origin;
        let offset = point(offset.x.round(), offset.y.round());
        window.with_element_offset(offset, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
