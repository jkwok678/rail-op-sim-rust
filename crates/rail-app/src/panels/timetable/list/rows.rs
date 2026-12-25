//! The rows: one height for services and comments, so only those on screen are built.

use std::ops::Range;

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
    },
    prelude::*,
    *,
};
use rail_core::timetable::{ServiceOrder, Timetable, TimetableEntry, entries_in_order};
use rail_editor::timetable::{TimetableEditor, summarise_service};

use super::ServiceList;

const ROW_HEIGHT: Pixels = px(40.);

/// One entry, as it is shown.
pub(super) struct Row {
    /// The place among the entries of its kind, as the timetable stores them.
    at: usize,
    /// `None` for a comment.
    pub(super) reference: Option<SharedString>,
    title: SharedString,
    summary: Option<SharedString>,
    delete_label: SharedString,
}

/// why: a browser shows a line break in cut-short text as a space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn rows_of(timetable: &Timetable, order: ServiceOrder) -> Vec<Row> {
    entries_in_order(timetable, order)
        .into_iter()
        .map(|placed| match placed.entry {
            TimetableEntry::Comment(text) => {
                let shown = one_line(text);
                Row {
                    at: placed.at,
                    reference: None,
                    title: if shown.is_empty() {
                        "(empty comment)".into()
                    } else {
                        shown.into()
                    },
                    summary: None,
                    delete_label: format!("Delete comment {text}")
                        .trim_end()
                        .to_owned()
                        .into(),
                }
            }
            TimetableEntry::Service(service) => Row {
                at: placed.at,
                reference: Some(service.reference.clone().into()),
                title: if service.reference.is_empty() {
                    "(no headcode)".into()
                } else {
                    one_line(&service.reference).into()
                },
                summary: Some(one_line(&summarise_service(service)).into()),
                delete_label: format!("Delete {}", service.reference).into(),
            },
        })
        .collect()
}

impl Row {
    pub(super) fn is_selected(&self, timetable: &TimetableEditor) -> bool {
        match &self.reference {
            Some(reference) => timetable.selected_ref() == Some(reference.as_ref()),
            None => timetable.selected_comment() == Some(self.at),
        }
    }

    /// why: two services can share a headcode, so ids go by place.
    fn id(&self, part: &str) -> SharedString {
        let kind = if self.reference.is_some() {
            "service"
        } else {
            "comment"
        };
        format!("{part}{kind}-{}", self.at).into()
    }
}

fn line(text: SharedString) -> Div {
    div().w_full().truncate().child(text)
}

impl ServiceList {
    pub(super) fn entry_rows(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        range
            .filter_map(|index| self.rows.get(index))
            .map(|row| self.entry_row(row, cx))
            .collect()
    }

    fn entry_row(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let selected = row.is_selected(self.timetable.read(cx));
        let theme = cx.theme();
        let (accent, border, ring) = (theme.accent, theme.border, theme.ring);
        let (muted, muted_text, danger) = (theme.muted, theme.muted_foreground, theme.danger);
        let comment = row.reference.is_none();
        let group = row.id("row-");
        let (reference, deleted, at) = (row.reference.clone(), row.reference.clone(), row.at);

        let said = match &row.summary {
            Some(summary) => format!("{} {summary}", row.title).into(),
            None => row.title.clone(),
        };
        let body = div()
            .id(row.id(""))
            .role(Role::Button)
            .aria_label(said)
            .aria_selected(selected)
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_center()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|style| style.border_color(ring))
            // why: as the kit's buttons, a press must not take the focus.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |timetable, _| match &reference {
                    Some(reference) => timetable.select_service(Some(reference), None),
                    None => timetable.select_comment(at),
                });
            }))
            .map(|this| match &row.summary {
                Some(summary) => this
                    .child(line(row.title.clone()).font_weight(FontWeight::MEDIUM))
                    .child(
                        line(summary.clone())
                            .text_size(px(10.))
                            .text_color(muted_text),
                    ),
                None => this.child(
                    line(row.title.clone())
                        .text_size(px(10.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(muted_text),
                ),
            })
            .test_support();

        let errors = row
            .reference
            .as_ref()
            .and_then(|reference| self.errors.get(reference.as_ref()));
        let badge = errors.map(|&errors| {
            let title = format!(
                "{errors} {}",
                if errors == 1 { "problem" } else { "problems" }
            );
            div()
                .id(row.id("errors-"))
                .aria_label(title.clone())
                .flex_none()
                .px_1()
                .bg(danger.opacity(0.15))
                .text_size(px(10.))
                .text_color(danger)
                .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
                .child(errors.to_string())
                .test_support()
        });

        let delete = Button::new(row.id("delete-"))
            .ghost()
            .xsmall()
            .icon(Lucide::Trash)
            .accessibility_label(row.delete_label.clone())
            .flex_none()
            .opacity(0.)
            .group_hover(group.clone(), |style| style.opacity(1.))
            .focus_visible(|style| style.opacity(1.))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |timetable, map| match &deleted {
                    Some(reference) => timetable.remove_service(reference, map, Some(at)),
                    None => timetable.remove_comment(at, map),
                });
            }));

        div()
            .group(group)
            .w_full()
            .h(ROW_HEIGHT)
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .border_b_1()
            .border_color(border.opacity(0.5))
            .when(comment, |this| this.bg(muted.opacity(0.5)))
            .when(selected, |this| this.bg(accent))
            .child(body)
            .children(badge)
            .child(delete)
            .into_any_element()
    }
}
