//! The side panel's contents while a session is open.

mod actions;
mod clock;
mod disruptions;
mod log;
mod routes;
mod summary;
mod trains;

use std::rc::Rc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonRounded, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::*,
    *,
};
use rail_core::timetable::Cell;
use rail_session::{
    operate_panel::{HIDE, PANEL_LABEL, SHOW},
    session::Session,
    shortcuts::ShortcutId,
};

use crate::{map_view::MapView, platform, shell::AppModel};

/// why: a short window has no room for every section, so the train list keeps
/// this much and the whole panel scrolls.
const TRAIN_LIST_MIN: Pixels = px(96.);

pub struct OperatePanel {
    session: Entity<Session>,
    map: Entity<MapView>,
    /// why: the train list builds its rows later, from a closure that must not keep the panel alive.
    entity: WeakEntity<Self>,
    /// The clock jump built up and not yet set.
    jump_minutes: u32,
    disruptions_shown: bool,
    hours: Option<disruptions::HoursBox>,
    log: log::LogList,
    scroll: ScrollHandle,
    trains_scroll: UniformListScrollHandle,
    actions_scroll: ScrollHandle,
    _observe: Subscription,
}

impl OperatePanel {
    /// Made anew for each session, and fills the side panel.
    pub fn new(
        session: Entity<Session>,
        map: Entity<MapView>,
        _app: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = cx.observe_in(&session, window, |this, _, window, cx| {
            this.follow_session(window, cx);
            cx.notify();
        });
        let mut panel = Self {
            session,
            map,
            entity: cx.weak_entity(),
            jump_minutes: 0,
            disruptions_shown: false,
            hours: None,
            log: log::LogList::new(),
            scroll: ScrollHandle::new(),
            trains_scroll: UniformListScrollHandle::new(),
            actions_scroll: ScrollHandle::new(),
            _observe: observe,
        };
        panel.follow_session(window, cx);
        panel
    }

    /// Brings what the panel keeps of its own into line with the session.
    fn follow_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.log.follow(self.session.read(cx));
        if !clock::jump_allowed(self.session.read(cx)) {
            self.jump_minutes = 0;
        }
        self.follow_hours(window, cx);
    }
}

/// A click handler that acts on the session, as the keys do.
fn act(
    session: &Entity<Session>,
    action: impl Fn(&mut Session) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let session = session.clone();
    move |_, _, cx| {
        session.update(cx, |session, cx| {
            action(session);
            cx.notify();
        });
    }
}

fn centre(map: &Entity<MapView>, (gx, gy): (i32, i32), cx: &mut App) {
    map.update(cx, |map, cx| map.centre_on(Cell { gx, gy }, cx));
}

/// The web app's smallest button: 24 points high with square corners.
fn button(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .xsmall()
        .h_6()
        .px_2()
        .rounded(ButtonRounded::None)
}

fn ghost(id: impl Into<ElementId>) -> Button {
    button(id).ghost()
}

fn keyed(title: &str, id: ShortcutId) -> String {
    format!("{title} ({})", id.shortcut().display(platform::IS_MAC))
}

/// A section's title bar, with its buttons at the right.
fn header(cx: &App) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_1()
        .border_t_1()
        .border_color(cx.theme().border)
}

fn title(text: &'static str) -> Div {
    div()
        .flex_none()
        .font_weight(FontWeight::MEDIUM)
        .child(text)
}

fn show_hide(shown: bool) -> &'static str {
    if shown { HIDE } else { SHOW }
}

/// why: the web app's Tailwind colours, which the theme has no names for.
#[derive(Clone, Copy)]
enum Ink {
    Amber,
    Sky,
}

fn ink(ink: Ink, cx: &App) -> Hsla {
    let dark = cx.theme().mode.is_dark();
    let hex = match (ink, dark) {
        (Ink::Amber, false) => 0x00bb_4d00,
        (Ink::Amber, true) => 0x00ff_d230,
        (Ink::Sky, false) => 0x0000_69a8,
        (Ink::Sky, true) => 0x0074_d4ff,
    };
    rgb(hex).into()
}

/// why: GPUI would scroll the panel as well as the list the wheel is over.
fn keep_wheel(container: Div, scrolls: impl Fn() -> bool + 'static) -> Div {
    container.on_scroll(move |_, _, cx| {
        if scrolls() {
            cx.stop_propagation();
        }
    })
}

impl Render for OperatePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = Rc::new(cx.entity());
        let cx: &App = cx;
        let session = self.session.read(cx);
        let notice = session.notice.clone().filter(|notice| !notice.is_empty());
        let content = div()
            .id("operate-panel")
            .aria_label(PANEL_LABEL)
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .text_xs()
            .line_height(px(16.))
            .child(clock::controls(&self.session, session, cx))
            .children(clock::jump(&this, &self.session, session, self, cx))
            .child(routes::controls(&self.session, session, cx))
            .children(notice.map(|notice| routes::notice(notice, cx)))
            .child(trains::list(self, session, cx))
            .child(actions::section(self, session, cx))
            .child(disruptions::section(&this, self, session, cx))
            .children(summary::section(&self.session, session, cx))
            .child(log::header(&self.session, session, cx))
            .children(log::lines(&self.session, session, &self.log, cx))
            .test_support();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(content)
            .vertical_scrollbar(&self.scroll)
    }
}
