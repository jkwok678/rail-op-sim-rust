//! The one question before work is lost, so every way of losing it says the same thing.

use std::sync::Arc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::RailMap,
    timetable::{SimTime, Timetable, format_sim_time},
};
use rail_session::plural::plural;

use super::{Question, Shell};

const DESCRIPTION: &str = "You will lose the work below. Undo cannot bring it back, and the autosaved copy is overwritten too.";
const NO_FILE: &str = "An operating session cannot be saved to a file.";
const LEAVE_TITLE: &str = "Leave operate mode?";
const LEAVE: &str = "The running session will be lost. The railway and timetable are kept.";

/// What the question says.
pub(super) struct Prompt {
    pub title: String,
    pub confirm: &'static str,
    pub at_stake: AtStake,
    /// What came of keeping a copy.
    pub status: Option<String>,
}

/// The work that would be lost, and the documents it is in.
pub(super) struct AtStake {
    /// Each kind of work, and how much of it.
    pub lost: Vec<(&'static str, String)>,
    pub map: Arc<RailMap>,
    pub timetable: Arc<Timetable>,
}

impl AtStake {
    pub fn loses(&self, kind: &str) -> bool {
        self.lost.iter().any(|&(lost, _)| lost == kind)
    }
}

fn list_of(counts: &[(usize, &str)]) -> Option<String> {
    let parts: Vec<String> = counts
        .iter()
        .filter(|&&(n, _)| n > 0)
        .map(|&(n, word)| plural(n, word))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The work that goes when a railway, a timetable or both are replaced.
/// `session` is the time of a session that has started.
pub(super) fn at_stake(
    railway: Option<&RailMap>,
    timetable: Option<&Timetable>,
    session: Option<SimTime>,
) -> Vec<(&'static str, String)> {
    let railway = railway.and_then(|map| {
        let others =
            map.named_locations().count() + map.concourses().count() + map.parapets().count();
        list_of(&[
            (map.total_track(), "track element"),
            (others, "other element"),
            (map.texts().count(), "label"),
            (map.pictures().count(), "picture"),
        ])
    });
    let timetable = timetable.and_then(|timetable| {
        list_of(&[
            (timetable.services.len(), "service"),
            (timetable.comments.len(), "comment"),
        ])
    });
    let session = session.map(|time| format!("at {}", format_sim_time(time, true)));
    [
        ("Railway", railway),
        ("Timetable", timetable),
        ("Operating session", session),
    ]
    .into_iter()
    .filter_map(|(kind, lost)| Some((kind, lost?)))
    .collect()
}

fn card(id: &'static str, title: String, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .aria_label(title.clone())
        .occlude()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(448.))
        .max_w_full()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .text_xs()
        .shadow_lg()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(div().text_base().font_weight(FontWeight::BOLD).child(title))
}

fn cancel(cx: &mut Context<Shell>) -> Button {
    Button::new("replace-cancel")
        .outline()
        .small()
        .label("Cancel")
        .on_click(cx.listener(|shell, _, window, cx| shell.keep_work(window, cx)))
}

fn confirm(label: &'static str, cx: &mut Context<Shell>) -> Button {
    Button::new("replace-confirm")
        .danger()
        .small()
        .label(label)
        .on_click(cx.listener(|shell, _, window, cx| shell.answer_yes(window, cx)))
}

fn replace_card(prompt: &Prompt, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    let lost = prompt.at_stake.lost.iter().map(|(kind, work)| {
        let text = format!("{kind} \u{2014} {work}");
        div()
            .id(SharedString::from(format!("lost {kind}")))
            .aria_label(text.clone())
            .child(text)
            .test_support()
    });
    let loses = |kind: &str| prompt.at_stake.loses(kind);
    let copy = (loses("Railway") || loses("Timetable")).then(|| {
        Button::new("replace-copy")
            .outline()
            .small()
            .label("Save a copy")
            .on_click(cx.listener(|shell, _, window, cx| shell.save_copy(window, cx)))
    });
    card("replace-work", prompt.title.clone(), cx)
        .child(div().text_color(muted).child(DESCRIPTION))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .border_1()
                .border_color(danger.opacity(0.3))
                .bg(danger.opacity(0.05))
                .children(lost),
        )
        .children(loses("Operating session").then(|| div().text_color(muted).child(NO_FILE)))
        .children(prompt.status.clone().map(|status| {
            div()
                .id("replace-status")
                .aria_label(status.clone())
                .text_color(muted)
                .child(status)
                .test_support()
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .children(copy)
                .child(div().flex_1())
                .child(cancel(cx))
                .child(confirm(prompt.confirm, cx)),
        )
        .test_support()
}

fn leave_card(cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    card("leave-operate", LEAVE_TITLE.to_owned(), cx)
        .child(div().text_color(muted).child(LEAVE))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(cancel(cx))
                .child(confirm("OK", cx)),
        )
        .test_support()
}

/// Over the whole window, with the question in the middle.
pub(super) fn question_dialog(
    question: &Question,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let card = match question {
        Question::Replace { prompt, .. } => replace_card(prompt, cx).into_any_element(),
        Question::Leave(_) => leave_card(cx).into_any_element(),
    };
    div()
        .id("replace-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .bg(black().opacity(0.4))
        .child(card)
}
