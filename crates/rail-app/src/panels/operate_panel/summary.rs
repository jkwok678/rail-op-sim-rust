//! The scorecard: its headline, and the whole of it when asked for.

use gpui_kit::{component::ActiveTheme as _, prelude::*, *};
use rail_session::{
    performance_summary::{
        EVENT_COLUMNS, IncidentSeverity, SUMMARY_TITLE, ScoreLine, ScoredSummary, event_cells,
        summarise_performance,
    },
    session::Session,
};

use super::{Ink, act, ghost, header, ink, show_hide, title};

/// The five columns of figures. The first column takes what is left.
const FIGURE_WIDTHS: [Pixels; 5] = [px(48.), px(40.), px(40.), px(60.), px(64.)];

fn severity(severity: IncidentSeverity, cx: &App) -> Hsla {
    match severity {
        IncidentSeverity::Warning => ink(Ink::Amber, cx),
        IncidentSeverity::Error => cx.theme().danger,
    }
}

fn headline(summary: &ScoredSummary, cx: &App) -> impl IntoElement + use<> {
    let mut text = String::new();
    let mut colours = Vec::new();
    for (at, part) in summary.summary.headline.iter().enumerate() {
        if at > 0 {
            text.push_str(" · ");
        }
        let start = text.len();
        text.push_str(&part.text);
        if let Some(level) = part.severity {
            let style = HighlightStyle::color(severity(level, cx));
            colours.push((start..text.len(), style));
        }
    }
    div()
        .id("summary-headline")
        .aria_label(text.clone())
        .min_w_0()
        .truncate()
        .text_size(px(10.))
        .text_color(cx.theme().muted_foreground)
        .child(StyledText::new(text).with_highlights(colours))
        .test_support()
}

fn table_row(cells: [String; 6], label_colour: Hsla, colour: Hsla) -> Div {
    let [label, figures @ ..] = cells;
    div()
        .flex()
        .py_0p5()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(label_colour)
                .child(label),
        )
        .children(figures.into_iter().zip(FIGURE_WIDTHS).map(|(text, width)| {
            div()
                .flex_none()
                .w(width)
                .flex()
                .justify_end()
                .text_color(colour)
                .child(text)
        }))
}

fn score(summary: &ScoredSummary, cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let line = div().id("score").flex().mb_1p5();
    match summary.score_line() {
        ScoreLine::Scored { percent, rating } => line
            .aria_label(format!("Score {percent} · {rating}"))
            .gap_1()
            .child(div().text_color(muted).child("Score"))
            .child(div().font_weight(FontWeight::MEDIUM).child(percent))
            .child(div().text_color(muted).child(format!("· {rating}"))),
        ScoreLine::NotScored(message) => line.aria_label(message).text_color(muted).child(message),
    }
    .test_support()
}

fn details(summary: &ScoredSummary, cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let foreground = cx.theme().foreground;
    let mut columns = EVENT_COLUMNS.map(str::to_owned);
    // why: the web app gives the first column its heading only to screen readers.
    if let Some(first) = columns.first_mut() {
        first.clear();
    }
    let totals = summary.total_rows().into_iter().map(|row| {
        let colour = match row.severity {
            Some(level) => severity(level, cx),
            None if row.muted => muted,
            None => foreground,
        };
        div()
            .flex()
            .justify_between()
            .gap_3()
            .py(px(1.))
            .child(div().text_color(muted).child(row.label))
            .child(div().flex_none().text_color(colour).child(row.value))
    });
    div()
        .id("summary-details")
        .aria_label(SUMMARY_TITLE)
        .flex()
        .flex_col()
        .px_3()
        .py_1p5()
        .border_t_1()
        .border_color(cx.theme().border)
        .text_size(px(10.))
        .line_height(px(14.))
        .child(score(summary, cx))
        .child(table_row(columns, muted, muted))
        .children(
            summary
                .summary
                .events
                .iter()
                .map(|row| table_row(event_cells(row), muted, foreground)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .mt_1p5()
                .pt_1p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .children(totals),
        )
        .children(
            summary
                .max_lateness
                .line
                .clone()
                .map(|line| div().mt_0p5().text_color(muted).child(line)),
        )
        .test_support()
}

pub(super) fn section(
    entity: &Entity<Session>,
    session: &Session,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let summary = summarise_performance(session.view.as_deref()?);
    let shown = session.show_summary;
    let head = header(cx)
        .child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(title(SUMMARY_TITLE))
                .child(headline(&summary, cx)),
        )
        .child(
            ghost("toggle-summary")
                .flex_none()
                .label(show_hide(shown))
                .aria_expanded(shown)
                .on_click(act(entity, Session::toggle_summary)),
        );
    Some(
        div()
            .flex_none()
            .child(head)
            .children(shown.then(|| details(&summary, cx))),
    )
}
