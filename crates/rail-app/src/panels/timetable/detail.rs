//! The chosen service or comment, and its actions.

mod action_form;
mod actions;
mod service;
mod tools;

use std::sync::Arc;

use gpui_kit::{component::ActiveTheme as _, prelude::*, *};
use rail_core::{
    map::RailMap,
    timetable::{Service, Timetable, TimetableEntry, entries_of, location_names},
};
use rail_editor::{Editor, timetable::TimetableEditor};

use self::{actions::AddAction, actions::OpenAction, service::ServiceForm, tools::ServiceTools};
use super::fields::{FieldEvent, TextField};

/// The children of the scrolling column above the first action row.
const ROWS_BEFORE_ACTIONS: usize = 3;

struct OpenService {
    load: u64,
    /// The service as last synced, and its place among the services.
    seen: Service,
    at: usize,
    form: Entity<ServiceForm>,
}

struct OpenComment {
    load: u64,
    at: usize,
    field: Entity<TextField>,
    _typed: Subscription,
}

pub struct EntryDetail {
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
    /// The railway's location names, as of its `revision`.
    locations: (u64, Vec<String>),
    service: Option<OpenService>,
    /// why: kept for one more change of service, as its headcode box is only told it was left once it is gone.
    left: Option<Entity<ServiceForm>>,
    action: Option<OpenAction>,
    comment: Option<OpenComment>,
    tools: Entity<ServiceTools>,
    add: AddAction,
    scroll: ScrollHandle,
}

impl EntryDetail {
    pub fn new(
        timetable: Entity<TimetableEditor>,
        railway: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&timetable, window, |this, _, window, cx| {
            this.sync(window, cx);
        })
        .detach();
        cx.observe_in(&railway, window, |this, railway, window, cx| {
            // why: the railway says much that changes nothing here, such as where the pointer is.
            if railway.read(cx).revision() != this.locations.0 {
                this.read_locations(cx);
                this.sync(window, cx);
            }
        })
        .detach();
        let tools = cx.new(|cx| ServiceTools::new(timetable.clone(), railway.clone(), window, cx));
        let add = AddAction::new(window, cx);
        let mut this = Self {
            timetable,
            railway,
            locations: (0, Vec::new()),
            service: None,
            left: None,
            action: None,
            comment: None,
            tools,
            add,
            scroll: ScrollHandle::new(),
        };
        this.read_locations(cx);
        this.sync(window, cx);
        this
    }

    fn read_locations(&mut self, cx: &App) {
        let railway = self.railway.read(cx);
        self.locations = (railway.revision(), location_names(railway.map()));
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.timetable.read(cx);
        let load = document.load_count();
        let timetable = Arc::clone(document.timetable());
        let selected = document.selected_ref().map(str::to_owned);
        let comment = document.selected_comment();
        let action = document.selected_action();
        let pick = document.pending_cell_pick().cloned();

        self.sync_service(load, &timetable, selected.as_deref(), window, cx);
        self.sync_action(&timetable, action, pick.as_ref(), window, cx);
        self.sync_comment(load, &timetable, comment, window, cx);
        cx.notify();
    }

    fn sync_service(
        &mut self,
        load: u64,
        timetable: &Timetable,
        selected: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = selected.and_then(|selected| {
            let at = timetable
                .services
                .iter()
                .position(|s| s.reference == selected)?;
            Some((at, timetable.services.get(at)?))
        });
        let same = match (&self.service, found) {
            (Some(open), Some((_, service))) => {
                open.load == load && is_same_service(open, timetable, service)
            }
            _ => false,
        };
        if !same {
            if let Some(open) = self.service.take() {
                self.left = (open.load == load).then_some(open.form);
                self.action = None;
                self.end_field_edit(cx);
            }
            if let Some((at, service)) = found {
                let form = cx.new(|_| {
                    ServiceForm::new(
                        self.timetable.clone(),
                        self.railway.clone(),
                        service.reference.clone(),
                    )
                });
                self.service = Some(OpenService {
                    load,
                    seen: service.clone(),
                    at,
                    form,
                });
            }
        }
        if let (Some(open), Some((at, service))) = (&mut self.service, found) {
            open.at = at;
            open.seen = service.clone();
            let taken: Vec<String> = timetable
                .services
                .iter()
                .filter(|s| s.reference != service.reference)
                .map(|s| s.reference.clone())
                .collect();
            open.form
                .update(cx, |form, cx| form.sync(service, &taken, window, cx));
        }
        let shown = found.map(|(_, service)| (load, service));
        self.tools
            .update(cx, |tools, cx| tools.sync(shown, window, cx));
    }

    fn edit_timetable(
        &self,
        cx: &mut Context<Self>,
        write: impl FnOnce(&mut TimetableEditor, &RailMap),
    ) {
        let map = Arc::clone(self.railway.read(cx).map());
        self.timetable.update(cx, |timetable, cx| {
            write(timetable, &map);
            cx.notify();
        });
    }

    fn end_field_edit(&self, cx: &mut Context<Self>) {
        self.timetable
            .update(cx, |timetable, _| timetable.end_field_edit());
    }

    fn sync_comment(
        &mut self,
        load: u64,
        timetable: &Timetable,
        selected: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = selected.and_then(|at| {
            entries_of(timetable)
                .into_iter()
                .find_map(|placed| match placed.entry {
                    TimetableEntry::Comment(text) if placed.at == at => Some((at, text.to_owned())),
                    _ => None,
                })
        });
        let Some((at, text)) = found else {
            self.comment = None;
            return;
        };
        if self
            .comment
            .as_ref()
            .is_none_or(|open| open.load != load || open.at != at)
        {
            let field =
                cx.new(|cx| TextField::new("comment", "Comment", "Trains to Barton", window, cx));
            let typed = cx.subscribe(&field, move |this, _, event: &FieldEvent<String>, cx| {
                this.on_comment(at, event, cx);
            });
            self.comment = Some(OpenComment {
                load,
                at,
                field,
                _typed: typed,
            });
        }
        if let Some(open) = &self.comment {
            open.field
                .update(cx, |field, cx| field.sync(&text, window, cx));
        }
    }

    fn on_comment(&mut self, at: usize, event: &FieldEvent<String>, cx: &mut Context<Self>) {
        match event {
            FieldEvent::Commit(text) => {
                self.edit_timetable(cx, |timetable, map| {
                    timetable.update_comment(at, text, Some(map));
                });
            }
            FieldEvent::Blur => self.end_field_edit(cx),
        }
    }
}

/// Whether `service`, now selected, is the one the form was made for, perhaps renamed.
fn is_same_service(open: &OpenService, timetable: &Timetable, service: &Service) -> bool {
    let held = &open.seen.reference;
    if *held == service.reference {
        return true;
    }
    // why: a rename, typed or undone, leaves the old headcode nowhere and everything else as it was.
    !timetable.services.iter().any(|s| s.reference == *held)
        && timetable
            .services
            .get(open.at)
            .is_some_and(|s| s.reference == service.reference)
        && Service {
            reference: held.clone(),
            ..service.clone()
        } == open.seen
}

impl Render for EntryDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let column = div()
            .id("entry-detail")
            .size_full()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .text_xs()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let column = if let Some(open) = &self.service {
            column
                .p_2()
                .child(div().flex_none().child(open.form.clone()))
                .child(div().flex_none().child(self.tools.clone()))
                .child(self.actions_header(cx))
                .children(self.action_rows(cx))
        } else if let Some(open) = &self.comment {
            column.p_2().child(open.field.clone())
        } else {
            let empty = if self.timetable.read(cx).timetable().services.is_empty() {
                "No services yet. Add one to begin."
            } else {
                "Choose a service on the left."
            };
            column.p_3().child(
                div()
                    .id("detail-empty")
                    .aria_label(empty)
                    .text_color(cx.theme().muted_foreground)
                    .child(empty)
                    .test_support(),
            )
        };
        column.test_support()
    }
}
