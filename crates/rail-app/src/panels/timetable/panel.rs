//! The timetable editor's side panel: its header, the three views and the list of problems.

mod issues;

use std::sync::Arc;

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_core::{map::RailMap, timetable::SimTime};
use rail_editor::{Editor, timetable::TimetableEditor};
use rail_session::shortcuts::ShortcutId;

use self::issues::Issues;
pub use super::analysis::SaveAnalysis;
use super::{
    analysis::AnalysisPanel,
    detail::EntryDetail,
    fields::{FieldEvent, TextField, TimeField},
    list::ServiceList,
};
use crate::commands::Command;

/// The fields of the header, made anew for each timetable loaded.
struct Header {
    loaded: u64,
    title: Entity<TextField>,
    day_starts: Entity<TimeField>,
    _subscriptions: [Subscription; 2],
}

pub struct TimetablePanel {
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
    header: Header,
    list: Entity<ServiceList>,
    detail: Entity<EntryDetail>,
    analysis: Entity<AnalysisPanel>,
    issues: Issues,
}

impl EventEmitter<SaveAnalysis> for TimetablePanel {}

/// Changes the timetable and tells whoever shows it.
fn edit(
    timetable: &Entity<TimetableEditor>,
    railway: &Entity<Editor>,
    cx: &mut App,
    edit: impl FnOnce(&mut TimetableEditor, Option<&RailMap>),
) {
    let map = Arc::clone(railway.read(cx).map());
    timetable.update(cx, |timetable, cx| {
        edit(timetable, Some(&map));
        cx.notify();
    });
}

impl Header {
    fn new(loaded: u64, window: &mut Window, cx: &mut Context<TimetablePanel>) -> Self {
        let title =
            cx.new(|cx| TextField::new("timetable-title", "Timetable", "Untitled", window, cx));
        let day_starts =
            cx.new(|cx| TimeField::new("timetable-day-starts", "Day starts", window, cx));
        let titled = cx.subscribe(&title, |this, _, event: &FieldEvent<String>, cx| {
            edit(
                &this.timetable,
                &this.railway,
                cx,
                |timetable, map| match event {
                    FieldEvent::Commit(title) => timetable.set_title(title, map),
                    FieldEvent::Blur => timetable.end_field_edit(),
                },
            );
        });
        let started = cx.subscribe(&day_starts, |this, _, event: &FieldEvent<SimTime>, cx| {
            edit(
                &this.timetable,
                &this.railway,
                cx,
                |timetable, map| match event {
                    FieldEvent::Commit(time) => timetable.set_start_time(*time, map),
                    FieldEvent::Blur => timetable.end_field_edit(),
                },
            );
        });
        Self {
            loaded,
            title,
            day_starts,
            _subscriptions: [titled, started],
        }
    }
}

impl TimetablePanel {
    pub fn new(
        timetable: Entity<TimetableEditor>,
        railway: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        macro_rules! view {
            ($view:ty) => {
                cx.new(|cx| <$view>::new(timetable.clone(), railway.clone(), window, cx))
            };
        }
        let list = view!(ServiceList);
        let detail = view!(EntryDetail);
        let analysis = view!(AnalysisPanel);
        cx.observe_in(&timetable, window, |this, _, window, cx| {
            this.follow(window, cx);
        })
        .detach();
        // why: its button is drawn here.
        cx.observe(&analysis, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&analysis, |_, _, file: &SaveAnalysis, cx| {
            cx.emit(SaveAnalysis {
                file_name: file.file_name.clone(),
                text: file.text.clone(),
            });
        })
        .detach();
        let header = Header::new(timetable.read(cx).load_count(), window, cx);
        let mut panel = Self {
            timetable,
            railway,
            header,
            list,
            detail,
            analysis,
            issues: Issues::default(),
        };
        panel.follow(window, cx);
        panel
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let loaded = self.timetable.read(cx).load_count();
        // why: a box keeps half-typed text, which belongs to the timetable it was typed in.
        if loaded != self.header.loaded {
            self.header = Header::new(loaded, window, cx);
        }
        let held = self.timetable.read(cx);
        let timetable = held.timetable();
        let title = timetable.title.clone().unwrap_or_default();
        let start = timetable.start_time;
        self.issues.follow(held);
        self.header
            .title
            .update(cx, |field, cx| field.sync(&title, window, cx));
        self.header
            .day_starts
            .update(cx, |field, cx| field.sync(start, window, cx));
        cx.notify();
    }

    fn history_button(
        &self,
        id: &'static str,
        shortcut: ShortcutId,
        icon: Lucide,
        live: bool,
        step: fn(&mut TimetableEditor, Option<&RailMap>),
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .ghost()
            .small()
            .icon(icon)
            .accessibility_label(shortcut.shortcut().label)
            .tooltip(Command::Key(shortcut).tooltip())
            .disabled(!live)
            .on_click(cx.listener(move |this, _, _, cx| {
                edit(&this.timetable, &this.railway, cx, step);
            }))
    }

    fn header_row(&mut self, cx: &mut Context<Self>) -> Div {
        let held = self.timetable.read(cx);
        let (can_undo, can_redo) = (held.can_undo(), held.can_redo());
        let undo = self.history_button(
            "timetable-undo",
            ShortcutId::Undo,
            Lucide::Undo2,
            can_undo,
            TimetableEditor::undo,
            cx,
        );
        let redo = self.history_button(
            "timetable-redo",
            ShortcutId::Redo,
            Lucide::Redo2,
            can_redo,
            TimetableEditor::redo,
            cx,
        );
        let analyse = self.analysis.update(cx, |analysis, cx| analysis.button(cx));
        div()
            .flex()
            .flex_none()
            .items_end()
            .gap_2()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().min_w_0().child(self.header.title.clone()))
            .child(
                div()
                    .w_24()
                    .flex_none()
                    .child(self.header.day_starts.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .child(undo)
                    .child(redo)
                    .child(analyse),
            )
    }

    fn load_error(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let message = SharedString::from(self.timetable.read(cx).load_error()?.to_owned());
        let theme = cx.theme();
        Some(
            div()
                .id("timetable-load-error")
                .aria_label(message.clone())
                .flex()
                .flex_none()
                .items_start()
                .gap_2()
                .px_3()
                .py_1p5()
                .border_b_1()
                .border_color(theme.border)
                .bg(theme.danger.opacity(0.1))
                .text_size(px(10.))
                .text_color(theme.danger)
                .child(div().flex_1().min_w_0().child(message))
                .child(
                    Button::new("dismiss-load-error")
                        .link()
                        .xsmall()
                        .flex_none()
                        .label("Dismiss")
                        .on_click(cx.listener(|this, _, _, cx| {
                            edit(&this.timetable, &this.railway, cx, |timetable, _| {
                                timetable.set_load_error(None);
                            });
                        })),
                )
                .test_support(),
        )
    }
}

impl Render for TimetablePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.header_row(cx);
        let load_error = self.load_error(cx);
        let issues = self.issues.render(&self.timetable, cx);
        div()
            .id("timetable-editor")
            .aria_label("Timetable editor")
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .text_xs()
            .child(header)
            .children(load_error)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.list.clone())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(div().flex_1().min_h_0().child(self.detail.clone()))
                            .child(issues),
                    ),
            )
            .child(self.analysis.clone())
            .test_support()
    }
}
