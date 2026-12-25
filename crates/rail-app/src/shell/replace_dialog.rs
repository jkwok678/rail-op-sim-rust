//! The one question before work is replaced, so every way of replacing it says the same thing.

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

use super::Shell;

const DESCRIPTION: &str = "You will lose the work below. Undo cannot bring it back, and the autosaved copy is overwritten too.";
const NO_FILE: &str = "An operating session cannot be saved to a file.";

/// What the question says.
pub(super) struct Prompt {
    pub title: String,
    pub confirm: &'static str,
    /// Each kind of work that would be lost, and how much of it.
    pub lost: Vec<(&'static str, String)>,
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

pub(super) fn replace_dialog(prompt: &Prompt, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    let lost = prompt.lost.iter().map(|(kind, work)| {
        let text = format!("{kind} \u{2014} {work}");
        div()
            .id(SharedString::from(format!("lost {kind}")))
            .aria_label(text.clone())
            .child(text)
            .test_support()
    });
    let session = prompt
        .lost
        .iter()
        .any(|&(kind, _)| kind == "Operating session");
    let card = div()
        .id("replace-work")
        .aria_label(prompt.title.clone())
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
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::BOLD)
                .child(prompt.title.clone()),
        )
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
        .children(session.then(|| div().text_color(muted).child(NO_FILE)))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("replace-cancel")
                        .outline()
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|shell, _, window, cx| {
                            shell.keep_work(window, cx);
                        })),
                )
                .child(
                    Button::new("replace-confirm")
                        .danger()
                        .small()
                        .label(prompt.confirm)
                        .on_click(cx.listener(|shell, _, window, cx| {
                            shell.replace_work(window, cx);
                        })),
                ),
        )
        .test_support();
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
