//! The rows of a service's actions, the open one's form and the list that adds one.

use std::sync::Arc;

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        searchable_list::{SearchableGroup, SearchableVec},
        select::{Select, SelectEvent, SelectState},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::RailMap,
    timetable::{Action, Timetable, action_time},
};
use rail_editor::timetable::{
    ACTION_KIND_OPTIONS, ActionGroup, ActionSeed, PendingCellPick, TimetableEditor,
    action_kind_label, create_action, describe_action, time_before,
};

use super::{
    EntryDetail, ROWS_BEFORE_ACTIONS,
    action_form::{ActionForm, ActionView, FormEvent},
};

type Kinds = SearchableVec<SearchableGroup<SharedString>>;

/// The list "Add an action".
pub(super) struct AddAction {
    select: Entity<SelectState<Kinds>>,
    _picked: Subscription,
}

impl AddAction {
    pub(super) fn new(window: &mut Window, cx: &mut Context<EntryDetail>) -> Self {
        let groups: Vec<SearchableGroup<SharedString>> = ActionGroup::ALL
            .into_iter()
            .map(|group| {
                SearchableGroup::new(group.label()).items(
                    ACTION_KIND_OPTIONS
                        .iter()
                        .filter(|option| option.group == group)
                        .map(|option| SharedString::from(option.label)),
                )
            })
            .collect();
        let select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(groups), None, window, cx).searchable(true)
        });
        let picked = cx.subscribe_in(&select, window, EntryDetail::on_add_action);
        Self {
            select,
            _picked: picked,
        }
    }
}

/// The action whose form is open.
pub(super) struct OpenAction {
    reference: String,
    index: usize,
    /// The action and its neighbours as last synced, to tell a moved action from another one.
    actions: Vec<Action>,
    timetable: Arc<Timetable>,
    form: Entity<ActionForm>,
    _said: Subscription,
}

impl OpenAction {
    /// Whether the action now selected is the one the form is open on.
    ///
    /// why: actions have no names, and two can be equal, so only an edit that
    /// shifted the selection keeps the form when the place changes.
    fn holds(&self, timetable: &Arc<Timetable>, actions: &[Action], index: usize) -> bool {
        if index == self.index {
            return true;
        }
        let appended = index == self.actions.len()
            && actions.len() == self.actions.len() + 1
            && actions.starts_with(&self.actions);
        !Arc::ptr_eq(timetable, &self.timetable)
            && !appended
            && actions.get(index) == self.actions.get(self.index)
    }
}

impl EntryDetail {
    pub(super) fn sync_action(
        &mut self,
        timetable: &Arc<Timetable>,
        selected: Option<usize>,
        pick: Option<&PendingCellPick>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.service.as_ref().and_then(|open| {
            let service = &open.seen;
            let index = selected?;
            Some((service, index, service.actions.get(index)?))
        });
        let Some((service, index, action)) = shown else {
            if self.action.take().is_some() {
                self.end_field_edit(cx);
            }
            return;
        };
        let same = self
            .action
            .as_ref()
            .is_some_and(|open| open.holds(timetable, &service.actions, index));
        // why: only when the selection moves, so that the player's own scrolling is not fought.
        let moved = !same || self.action.as_ref().is_some_and(|open| open.index != index);
        if moved {
            self.scroll.scroll_to_item(ROWS_BEFORE_ACTIONS + index);
        }
        if !same {
            if self.action.take().is_some() {
                self.end_field_edit(cx);
            }
            let form = cx.new(|_| ActionForm::new());
            let said = cx.subscribe(&form, Self::on_form);
            self.action = Some(OpenAction {
                reference: String::new(),
                index,
                actions: Vec::new(),
                timetable: Arc::clone(timetable),
                form,
                _said: said,
            });
        }
        let other_refs: Vec<String> = timetable
            .services
            .iter()
            .filter(|s| s.reference != service.reference)
            .map(|s| s.reference.clone())
            .collect();
        let pick =
            pick.filter(|pick| pick.service_ref == service.reference && pick.action_index == index);
        let view = ActionView {
            action,
            time_before: time_before(service, index),
            own_ref: &service.reference,
            other_refs: &other_refs,
            locations: &self.locations.1,
            pick: pick.map(|pick| (pick.field, pick.exit_index)),
        };
        if let Some(open) = &mut self.action {
            service.reference.clone_into(&mut open.reference);
            open.index = index;
            open.actions.clone_from(&service.actions);
            open.timetable = Arc::clone(timetable);
            open.form
                .update(cx, |form, cx| form.sync(&view, window, cx));
        }
    }

    fn on_form(&mut self, _: Entity<ActionForm>, event: &FormEvent, cx: &mut Context<Self>) {
        let Some(open) = &self.action else {
            return;
        };
        let (reference, index) = (open.reference.clone(), open.index);
        match event {
            FormEvent::Change(action) => {
                self.edit_timetable(cx, |timetable, map| {
                    timetable.update_action(&reference, index, action.clone(), Some(map));
                });
            }
            FormEvent::Pick(field, exit_index) => {
                let pick = PendingCellPick {
                    service_ref: reference,
                    action_index: index,
                    field: *field,
                    exit_index: *exit_index,
                };
                self.edit_timetable(cx, |timetable, _| timetable.begin_cell_pick(pick));
            }
            FormEvent::Blur => self.end_field_edit(cx),
        }
    }

    /// Writes to the actions of the service shown now.
    fn edit_shown(
        &self,
        cx: &mut Context<Self>,
        write: impl FnOnce(&mut TimetableEditor, &str, &RailMap),
    ) {
        let Some(reference) = self.timetable.read(cx).selected_ref().map(str::to_owned) else {
            return;
        };
        self.edit_timetable(cx, |timetable, map| write(timetable, &reference, map));
    }

    fn on_add_action(
        &mut self,
        select: &Entity<SelectState<Kinds>>,
        event: &SelectEvent<Kinds>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SelectEvent::Confirm(Some(label)) = event else {
            return;
        };
        let Some(kind) = ACTION_KIND_OPTIONS
            .iter()
            .find(|option| option.label == label.as_ref())
            .map(|option| option.kind)
        else {
            return;
        };
        // why: the list only adds, so it goes back to showing what it is for.
        select.update(cx, |select, cx| select.set_selected_index(None, window, cx));
        // why: in a browser opening the list takes the focus, which ends the edit of a field.
        self.end_field_edit(cx);
        self.edit_shown(cx, |timetable, reference, map| {
            let Some(service) = timetable.selected_service() else {
                return;
            };
            let count = service.actions.len();
            // why: the new action is seeded from the one before it, so a stopping pattern is a time change rather than retyping every field.
            let time = service.actions.last().and_then(action_time);
            let action = create_action(
                kind,
                ActionSeed {
                    time,
                    ..ActionSeed::default()
                },
            );
            timetable.add_action(reference, action, Some(map), None);
            timetable.select_action(Some(count));
        });
    }

    pub(super) fn actions_header(&self, cx: &App) -> Div {
        let empty = self
            .service
            .as_ref()
            .is_some_and(|open| open.seen.actions.is_empty());
        let note = empty.then(|| {
            let text = "A service needs a start, and a finish.";
            div()
                .id("no-actions")
                .aria_label(text)
                .text_size(px(10.))
                .italic()
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .test_support()
        });
        div()
            .flex_none()
            .mt_3()
            .child(
                div()
                    .mb_1()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(FontWeight::MEDIUM).child("Actions"))
                    .child(
                        div().w(px(192.)).child(
                            Select::new(&self.add.select)
                                .id("add-action")
                                .accessibility_label("Add an action")
                                .placeholder("Add an action\u{2026}")
                                .small()
                                .w_full()
                                .rounded_none()
                                .text_xs(),
                        ),
                    ),
            )
            .children(note)
    }

    pub(super) fn action_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = &self.service else {
            return Vec::new();
        };
        let count = open.seen.actions.len();
        let expanded = self.action.as_ref().map(|action| action.index);
        open.seen
            .actions
            .iter()
            .enumerate()
            .map(|(index, action)| {
                let form = self
                    .action
                    .as_ref()
                    .filter(|_| expanded == Some(index))
                    .map(|open| open.form.clone());
                row(index, count, action, form, cx)
            })
            .collect()
    }
}

fn row(
    index: usize,
    count: usize,
    action: &Action,
    form: Option<Entity<ActionForm>>,
    cx: &mut Context<EntryDetail>,
) -> AnyElement {
    let kind = action_kind_label(action.kind());
    let text = describe_action(action);
    let expanded = form.is_some();
    let id = |part: &str| SharedString::from(format!("action-{part}-{index}"));
    let toggle = Button::new(id("row"))
        .ghost()
        .xsmall()
        .flex_1()
        .flex_shrink_1()
        .min_w_0()
        .accessibility_label(format!("{kind} {text}"))
        .aria_expanded(expanded)
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .gap_1p5()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(cx.theme().muted_foreground)
                        .child(kind),
                )
                .child(div().flex_1().min_w_0().truncate().child(text)),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            let open = (!expanded).then_some(index);
            this.edit_timetable(cx, |timetable, _| timetable.select_action(open));
        }));
    let small = |part: &str, icon: Lucide, name: String| {
        Button::new(id(part))
            .ghost()
            .xsmall()
            .flex_none()
            .icon(icon)
            .accessibility_label(name)
    };
    let mover = |to: usize| {
        cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.edit_shown(cx, |timetable, reference, map| {
                timetable.move_action(reference, index, to, Some(map));
            });
        })
    };
    let up = small("up", Lucide::ArrowUp, format!("Move {kind} up"))
        .disabled(index == 0)
        .on_click(mover(index.saturating_sub(1)));
    let down = small("down", Lucide::ArrowDown, format!("Move {kind} down"))
        .disabled(index + 1 >= count)
        .on_click(mover(index + 1));
    let remove = small("remove", Lucide::Trash, format!("Remove {kind}")).on_click(cx.listener(
        move |this, _, _, cx| {
            this.edit_shown(cx, |timetable, reference, map| {
                timetable.remove_action(reference, index, Some(map));
            });
        },
    ));
    let border = cx.theme().border;
    div()
        .id(SharedString::from(format!("action-{index}")))
        .flex_none()
        .w_full()
        .min_w_0()
        .when(index > 0, |row| row.mt_1())
        .border_1()
        .border_color(border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .px_1p5()
                .py_1()
                .child(toggle)
                .child(up)
                .child(down)
                .child(remove),
        )
        .children(form.map(|form| {
            div()
                .border_t_1()
                .border_color(border.opacity(0.5))
                .p_1p5()
                .child(form)
        }))
        .test_support()
        .into_any_element()
}
