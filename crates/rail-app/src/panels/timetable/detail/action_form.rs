//! The fields of one action, whatever its kind.

mod slots;

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_core::timetable::{Action, ActionKind, Cell, SimTime, allows_warning};
use rail_editor::timetable::{
    ACTION_KIND_OPTIONS, ActionGroup, PickField, action_kind_label, change_action_kind,
};

use self::slots::{
    Slot, cell_of, id_of, label_of, layout, number_of, pick_field, set_number, set_time, text_of,
    time_of,
};
use crate::panels::timetable::fields::{
    CellField, CheckField, ChoiceField, FieldEvent, NumberField, PickPressed, TextField, TimeField,
};

const NO_REFS: &str = "No other services to refer to yet.";
const NO_LOCATIONS: &str = "This railway has no named platforms.";

/// What the form asks of whoever holds the action.
pub(super) enum FormEvent {
    Change(Action),
    /// Fill a cell from the next click on the map.
    Pick(PickField, Option<usize>),
    Blur,
}

/// What the form is synced from.
pub(super) struct ActionView<'a> {
    pub action: &'a Action,
    pub time_before: Option<SimTime>,
    pub own_ref: &'a str,
    pub other_refs: &'a [String],
    pub locations: &'a [String],
    /// The cell of this action being picked on the map.
    pub pick: Option<(PickField, Option<usize>)>,
}

#[derive(Clone)]
enum Field {
    Time(Entity<TimeField>),
    Number(Entity<NumberField>),
    Choice(Entity<ChoiceField>),
    Text(Entity<TextField>),
    Cell(Entity<CellField>),
}

impl Field {
    fn view(&self) -> AnyElement {
        match self {
            Self::Time(field) => field.clone().into_any_element(),
            Self::Number(field) => field.clone().into_any_element(),
            Self::Choice(field) => field.clone().into_any_element(),
            Self::Text(field) => field.clone().into_any_element(),
            Self::Cell(field) => field.clone().into_any_element(),
        }
    }
}

struct Exit {
    field: Entity<CellField>,
    _said: [Subscription; 2],
}

#[derive(Default)]
struct Body {
    kind: Option<ActionKind>,
    fields: Vec<(Slot, Field)>,
    exits: Vec<Exit>,
    warning: Option<Entity<CheckField>>,
    said: Vec<Subscription>,
}

/// The form of one action. It lasts as long as the action is open, so that the
/// list of kinds keeps the focus when the kind changes.
pub(super) struct ActionForm {
    /// The action as last synced, which each change starts from.
    action: Option<Action>,
    time_before: Option<SimTime>,
    kind: Option<(Entity<ChoiceField>, Subscription)>,
    body: Body,
}

impl EventEmitter<FormEvent> for ActionForm {}

impl ActionForm {
    pub(super) fn new() -> Self {
        Self {
            action: None,
            time_before: None,
            kind: None,
            body: Body::default(),
        }
    }

    pub(super) fn sync(
        &mut self,
        view: &ActionView<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = view.action;
        let kind = action.kind();
        self.action = Some(action.clone());
        self.time_before = view.time_before;
        self.sync_kind(kind, window, cx);
        if self.body.kind != Some(kind) {
            self.body = Self::make_body(action, window, cx);
        }
        let partners: Vec<String> = std::iter::once(view.own_ref.to_owned())
            .filter(|own| !view.other_refs.contains(own))
            .chain(view.other_refs.iter().cloned())
            .collect();
        let mut held = action.clone();
        for (slot, field) in &self.body.fields {
            let slot = *slot;
            match field {
                Field::Time(field) => {
                    let time = time_of(action, slot);
                    field.update(cx, |field, cx| field.sync(time, window, cx));
                }
                Field::Number(field) => {
                    let n = number_of(action, slot);
                    field.update(cx, |field, cx| field.sync(n, window, cx));
                }
                Field::Text(field) => {
                    if let Some(text) = text_of(&mut held, slot) {
                        field.update(cx, |field, cx| field.sync(text, window, cx));
                    }
                }
                Field::Choice(field) => {
                    let options = match slot {
                        Slot::Location => view.locations,
                        Slot::Partner => &partners,
                        _ => view.other_refs,
                    };
                    if let Some(value) = text_of(&mut held, slot) {
                        field.update(cx, |field, cx| field.sync(value, options, window, cx));
                    }
                }
                Field::Cell(field) => {
                    let picking = view.pick.is_some_and(|(f, _)| f == pick_field(slot));
                    if let Some(cell) = cell_of(&mut held, slot) {
                        field.update(cx, |field, cx| field.sync(*cell, picking, window, cx));
                    }
                }
            }
        }
        if let Action::FinishExit(exit) = action {
            self.body.exits.truncate(exit.exits.len());
            for index in self.body.exits.len()..exit.exits.len() {
                let made = Self::make_exit(index, window, cx);
                self.body.exits.push(made);
            }
            for (index, (row, cell)) in self.body.exits.iter().zip(&exit.exits).enumerate() {
                let picking = view.pick == Some((PickField::Exit, Some(index)));
                row.field
                    .update(cx, |field, cx| field.sync(*cell, picking, window, cx));
            }
        }
        if let Some(warning) = &self.body.warning {
            warning.update(cx, |field, cx| field.sync(action.warning(), window, cx));
        }
        cx.notify();
    }

    fn sync_kind(&mut self, kind: ActionKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(group) = ACTION_KIND_OPTIONS
            .iter()
            .find(|option| option.kind == kind)
            .map(|option| option.group)
        else {
            return;
        };
        if group == ActionGroup::AlongTheWay {
            self.kind = None;
            return;
        }
        let field = if let Some((field, _)) = &self.kind {
            field.clone()
        } else {
            let field = cx.new(|cx| ChoiceField::new("action-kind", "Kind", "", window, cx));
            let said = cx.subscribe(&field, Self::on_kind);
            self.kind = Some((field.clone(), said));
            field
        };
        let options: Vec<String> = ACTION_KIND_OPTIONS
            .iter()
            .filter(|option| option.group == group)
            .map(|option| option.label.to_owned())
            .collect();
        field.update(cx, |field, cx| {
            field.sync(action_kind_label(kind), &options, window, cx);
        });
    }

    fn on_kind(
        &mut self,
        _: Entity<ChoiceField>,
        event: &FieldEvent<String>,
        cx: &mut Context<Self>,
    ) {
        let FieldEvent::Commit(label) = event else {
            cx.emit(FormEvent::Blur);
            return;
        };
        let Some(action) = &self.action else {
            return;
        };
        if let Some(option) = ACTION_KIND_OPTIONS
            .iter()
            .find(|option| option.label == label.as_str())
            && option.kind != action.kind()
        {
            let changed = change_action_kind(action, option.kind, self.time_before);
            cx.emit(FormEvent::Change(changed));
        }
    }

    /// Makes a change to the action and asks for it to be kept.
    fn change(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Action)) {
        if let Some(mut action) = self.action.clone() {
            change(&mut action);
            cx.emit(FormEvent::Change(action));
        }
    }

    fn on_field<F: EventEmitter<FieldEvent<T>>, T: 'static>(
        field: &Entity<F>,
        cx: &mut Context<Self>,
        write: impl Fn(&mut Action, &T) + 'static,
    ) -> Subscription {
        cx.subscribe(
            field,
            move |this, _, event: &FieldEvent<T>, cx| match event {
                FieldEvent::Commit(value) => this.change(cx, |action| write(action, value)),
                FieldEvent::Blur => cx.emit(FormEvent::Blur),
            },
        )
    }

    fn make_body(action: &Action, window: &mut Window, cx: &mut Context<Self>) -> Body {
        let kind = action.kind();
        let mut body = Body {
            kind: Some(kind),
            ..Body::default()
        };
        for &slot in layout(kind).iter().copied().flatten() {
            let field = Self::make_field(slot, kind, &mut body.said, window, cx);
            body.fields.push((slot, field));
        }
        if allows_warning(action) {
            let field = cx
                .new(|cx| CheckField::new("action-warning", "Warn when this happens", window, cx));
            body.said
                .push(Self::on_field(&field, cx, |action, checked: &bool| {
                    action.set_warning(checked.then_some(true));
                }));
            body.warning = Some(field);
        }
        body
    }

    fn make_field(
        slot: Slot,
        kind: ActionKind,
        said: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Field {
        let (id, label) = (id_of(slot), label_of(slot, kind));
        match slot {
            Slot::Time | Slot::Arrive | Slot::Depart => {
                let field = cx.new(|cx| TimeField::new(id, label, window, cx));
                said.push(Self::on_field(&field, cx, move |action, time: &SimTime| {
                    set_time(action, slot, *time);
                }));
                Field::Time(field)
            }
            Slot::Dwell | Slot::Mass | Slot::Power | Slot::Speed => {
                let field = cx.new(|cx| NumberField::new(id, label, window, cx));
                said.push(Self::on_field(&field, cx, move |action, n: &f64| {
                    set_number(action, slot, *n);
                }));
                Field::Number(field)
            }
            Slot::Description => {
                let field = cx.new(|cx| TextField::new(id, label, "", window, cx));
                said.push(Self::on_field(&field, cx, move |action, text: &String| {
                    if let Some(held) = text_of(action, slot) {
                        held.clone_from(text);
                    }
                }));
                Field::Text(field)
            }
            Slot::From
            | Slot::Partner
            | Slot::Other
            | Slot::Next
            | Slot::NewRef
            | Slot::Location => {
                let hint = if slot == Slot::Location {
                    NO_LOCATIONS
                } else {
                    NO_REFS
                };
                let field = cx.new(|cx| ChoiceField::new(id, label, hint, window, cx));
                said.push(Self::on_field(&field, cx, move |action, text: &String| {
                    if let Some(held) = text_of(action, slot) {
                        held.clone_from(text);
                    }
                }));
                Field::Choice(field)
            }
            Slot::Rear | Slot::Front => {
                let field = cx.new(|cx| CellField::new(id, label, window, cx));
                said.push(Self::on_field(&field, cx, move |action, cell: &Cell| {
                    if let Some(held) = cell_of(action, slot) {
                        *held = *cell;
                    }
                }));
                said.push(cx.subscribe(&field, move |_, _, _: &PickPressed, cx| {
                    cx.emit(FormEvent::Pick(pick_field(slot), None));
                }));
                Field::Cell(field)
            }
        }
    }

    /// why: exits have no names, so each box stands for a place in the list.
    fn make_exit(index: usize, window: &mut Window, cx: &mut Context<Self>) -> Exit {
        let field = cx.new(|cx| {
            CellField::new(
                format!("action-exit-{index}"),
                format!("Exit {}", index + 1),
                window,
                cx,
            )
        });
        let typed = Self::on_field(&field, cx, move |action, cell: &Cell| {
            if let Action::FinishExit(a) = action
                && let Some(exit) = a.exits.get_mut(index)
            {
                *exit = *cell;
            }
        });
        let picked = cx.subscribe(&field, move |_, _, _: &PickPressed, cx| {
            cx.emit(FormEvent::Pick(PickField::Exit, Some(index)));
        });
        Exit {
            field,
            _said: [typed, picked],
        }
    }

    fn render_exits(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = self
            .body
            .exits
            .iter()
            .enumerate()
            .map(|(index, exit)| {
                let remove = Button::new(SharedString::from(format!("action-exit-{index}-remove")))
                    .ghost()
                    .small()
                    .flex_none()
                    .icon(Lucide::Trash)
                    .accessibility_label(format!("Remove exit {}", index + 1))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(cx, |action| {
                            if let Action::FinishExit(a) = action
                                && index < a.exits.len()
                            {
                                a.exits.remove(index);
                            }
                        });
                    }));
                div()
                    .flex()
                    .items_end()
                    .gap_1()
                    .child(div().flex_1().min_w_0().child(exit.field.clone()))
                    .child(remove)
                    .into_any_element()
            })
            .collect();
        let add = Button::new("action-exit-add")
            .outline()
            .xsmall()
            .icon(Lucide::Plus)
            .label("Add an exit")
            .on_click(cx.listener(|this, _, _, cx| {
                this.change(cx, |action| {
                    if let Action::FinishExit(a) = action {
                        a.exits.push(Cell { gx: 0, gy: 0 });
                    }
                });
            }));
        rows.push(div().flex().child(add).into_any_element());
        rows
    }
}

impl Render for ActionForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut fields = self.body.fields.iter();
        let mut rows: Vec<AnyElement> = Vec::new();
        if let Some((kind, _)) = &self.kind {
            rows.push(kind.clone().into_any_element());
        }
        let Some(kind) = self.body.kind else {
            return div().into_any_element();
        };
        for row in layout(kind) {
            let mut views = fields.by_ref().take(row.len()).map(|(_, f)| f.view());
            if row.len() == 1 {
                rows.extend(views);
            } else {
                rows.push(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap_1p5()
                        .children(&mut views)
                        .into_any_element(),
                );
            }
        }
        if kind == ActionKind::FinishExit {
            rows.extend(self.render_exits(cx));
        }
        if kind == ActionKind::FinishRemainHere {
            let text = "The train stays where the last action left it, under the signaller.";
            rows.push(
                div()
                    .id("action-remain")
                    .aria_label(text)
                    .text_size(px(10.))
                    .italic()
                    .text_color(cx.theme().muted_foreground)
                    .child(text)
                    .test_support()
                    .into_any_element(),
            );
        }
        rows.extend(self.body.warning.clone().map(IntoElement::into_any_element));
        div()
            .id("action-form")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1p5()
            .children(rows)
            .test_support()
            .into_any_element()
    }
}
