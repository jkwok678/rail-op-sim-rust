//! What is wrong with the timetable, or with the selected service.

use std::sync::Arc;

use gpui_kit::{
    component::{ActiveTheme as _, scroll::ScrollableElement as _},
    prelude::*,
    *,
};
use rail_core::timetable::Severity;
use rail_editor::timetable::TimetableEditor;

use super::TimetablePanel;

const HEIGHT: Pixels = px(112.);
/// why: past this many the list is as tall as it gets, so only the rows in view are built.
const VIRTUAL_FROM: usize = 30;

pub(super) struct Issues {
    /// The places in the editor's issues of those shown.
    shown: Arc<[usize]>,
    /// The service they are of, if not all.
    of: Option<String>,
    list: ListState,
}

impl Default for Issues {
    fn default() -> Self {
        Self {
            shown: Arc::default(),
            of: None,
            list: ListState::new(0, ListAlignment::Top, px(200.)),
        }
    }
}

impl Issues {
    pub(super) fn follow(&mut self, timetable: &TimetableEditor) {
        let service = timetable
            .selected_service()
            .map(|service| service.reference.as_str());
        let shown: Vec<usize> = (0..)
            .zip(timetable.issues())
            .filter(|(_, issue)| {
                service.is_none_or(|wanted| issue.service_ref.as_deref() == Some(wanted))
            })
            .map(|(at, _)| at)
            .collect();
        // why: a list told of new rows goes back to the top, which an edit should not do.
        if shown.len() != self.shown.len() || service != self.of.as_deref() {
            self.list.reset(shown.len());
        }
        self.shown = shown.into();
        self.of = service.map(str::to_owned);
    }

    pub(super) fn render(
        &self,
        timetable: &Entity<TimetableEditor>,
        cx: &mut Context<TimetablePanel>,
    ) -> AnyElement {
        let border = cx.theme().border;
        let body = div()
            .id("issues")
            .flex_none()
            .border_t_1()
            .border_color(border)
            .text_size(px(10.));
        let count = self.shown.len();
        if count == 0 {
            const NONE: &str = "No problems.";
            return body
                .aria_label(NONE)
                .px_2()
                .py_1()
                .text_color(cx.theme().muted_foreground)
                .child(NONE)
                .test_support()
                .into_any_element();
        }
        if count < VIRTUAL_FROM {
            return body
                .max_h(HEIGHT)
                .overflow_y_scroll()
                .children((0..count).map(|at| issue_row(&self.shown, timetable, at, cx)))
                .test_support()
                .into_any_element();
        }
        let (shown, timetable) = (Arc::clone(&self.shown), timetable.clone());
        let panel = cx.entity();
        let rows = list(self.list.clone(), move |at, _, cx| {
            panel.update(cx, |_, cx| issue_row(&shown, &timetable, at, cx))
        })
        .size_full();
        body.relative()
            .h(HEIGHT)
            .child(rows)
            .vertical_scrollbar(&self.list)
            .test_support()
            .into_any_element()
    }
}

/// One problem. A click on it selects what it is about.
fn issue_row(
    shown: &[usize],
    timetable: &Entity<TimetableEditor>,
    at: usize,
    cx: &mut Context<TimetablePanel>,
) -> AnyElement {
    let Some(issue) = shown
        .get(at)
        .and_then(|&issue| timetable.read(cx).issues().get(issue))
    else {
        return Empty.into_any_element();
    };
    let message = SharedString::from(issue.message.clone());
    let (service, action) = (issue.service_ref.clone(), issue.action_index);
    let color = match issue.severity {
        Severity::Error => cx.theme().danger,
        Severity::Warning => rgb(0x00fe_9a00).into(),
    };
    let timetable = timetable.clone();
    div()
        .id(("issue", at))
        .aria_label(message.clone())
        .w_full()
        .px_2()
        .py_0p5()
        .text_color(color)
        .cursor_pointer()
        .hover(|row| row.bg(cx.theme().muted))
        .child(message)
        .on_click(move |_, _, cx| {
            if let Some(service) = &service {
                timetable.update(cx, |timetable, cx| {
                    timetable.select_service(Some(service), action);
                    cx.notify();
                });
            }
        })
        .test_support()
        .into_any_element()
}
