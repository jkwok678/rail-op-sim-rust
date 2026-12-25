//! The performance log, which stays at its newest line unless scrolled up.

use gpui_kit::{
    component::{ActiveTheme as _, Disableable as _, scroll::ScrollableElement as _},
    prelude::*,
    *,
};
use rail_session::{
    file_stamp::FileTime,
    log_lines::{LOG_TITLE, LineTone, SAVE_LOG, line_tone},
    operate_panel::controls_live,
    session::Session,
    shortcuts::ShortcutId,
};

use super::{Ink, act, ghost, ink, keep_wheel, show_hide, title};
use crate::{commands::Command, fonts};

const HEIGHT: Pixels = px(192.);

/// The list's state, and which lines it was last told of.
pub(super) struct LogList {
    list: ListState,
    /// The sequence number of the first line and how many there are.
    first: u64,
    count: usize,
}

fn fresh() -> ListState {
    let list = ListState::new(0, ListAlignment::Top, px(200.));
    list.set_follow_mode(FollowMode::Tail);
    list
}

impl LogList {
    pub(super) fn new() -> Self {
        Self {
            list: fresh(),
            first: 0,
            count: 0,
        }
    }

    /// Tells the list what has come at the end and gone from the start.
    pub(super) fn follow(&mut self, session: &Session) {
        // why: a log shown again opens at its newest line.
        if !session.show_log {
            if self.count > 0 {
                *self = Self::new();
            }
            return;
        }
        let first = session.log.first().map_or(0, |line| line.seq);
        let last = session.log.last().map_or(0, |line| line.seq);
        let count = session.log.len();
        let old_last = self
            .first
            .saturating_add(u64::try_from(self.count).unwrap_or(u64::MAX))
            .saturating_sub(1);
        // why: a restart numbers its lines from the start again.
        if self.count > 0 && (count == 0 || first < self.first || last < old_last) {
            *self = Self::new();
        }
        let dropped = if self.count == 0 {
            0
        } else {
            usize::try_from(first - self.first).map_or(self.count, |gone| gone.min(self.count))
        };
        if dropped > 0 {
            self.list.splice(0..dropped, 0);
        }
        let kept = self.count - dropped;
        if count > kept {
            self.list.splice(kept..kept, count - kept);
        }
        self.first = first;
        self.count = count;
    }
}

pub(super) fn header(
    entity: &Entity<Session>,
    session: &Session,
    cx: &App,
) -> impl IntoElement + use<> {
    let live = controls_live(session.view.as_deref(), session.status);
    let saved = entity.clone();
    super::header(cx).child(title(LOG_TITLE)).child(
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                ghost("save-log")
                    .label(SAVE_LOG)
                    .disabled(!live)
                    .on_click(move |_, _, cx| {
                        saved.update(cx, |session, cx| {
                            session.save_performance_log(FileTime::now());
                            cx.notify();
                        });
                    }),
            )
            .child(
                ghost("toggle-log")
                    .label(show_hide(session.show_log))
                    .accessibility_label(if session.show_log {
                        "Hide performance log"
                    } else {
                        "Show performance log"
                    })
                    .tooltip(Command::Key(ShortcutId::OperateLog).tooltip())
                    .on_click(act(entity, Session::toggle_log)),
            ),
    )
}

fn line(session: &Session, at: usize, cx: &App) -> AnyElement {
    let Some(numbered) = session.log.get(at) else {
        return Empty.into_any_element();
    };
    let text = SharedString::from(numbered.line.text.clone());
    let colour = match line_tone(numbered.line.level) {
        LineTone::Plain => cx.theme().foreground,
        LineTone::Warning => ink(Ink::Amber, cx),
        LineTone::Error => cx.theme().danger,
    };
    div()
        .id(SharedString::from(format!("log-{}", numbered.seq)))
        .aria_label(text.clone())
        .w_full()
        .px_3()
        .text_color(colour)
        .child(text)
        .test_support()
        .into_any_element()
}

pub(super) fn lines(
    entity: &Entity<Session>,
    session: &Session,
    log: &LogList,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    if !session.show_log {
        return None;
    }
    let entity = entity.clone();
    let state = log.list.clone();
    let scrolls = state.clone();
    let body = list(state.clone(), move |at, _, cx| {
        line(entity.read(cx), at, cx)
    })
    .size_full()
    .py_1();
    Some(
        keep_wheel(div(), move || scrolls.max_offset_for_scrollbar().y > px(0.))
            .id("performance-log")
            .aria_label(LOG_TITLE)
            .relative()
            .flex_none()
            .h(HEIGHT)
            .border_t_1()
            .border_color(cx.theme().border)
            .font_family(fonts::HEADCODE_FAMILY)
            .text_size(px(10.))
            .line_height(px(14.))
            .child(body)
            .vertical_scrollbar(&state)
            .test_support(),
    )
}
