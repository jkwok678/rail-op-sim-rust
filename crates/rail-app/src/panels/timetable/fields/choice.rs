//! A tick box and a list to choose from.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        checkbox::Checkbox,
        searchable_list::SearchableVec,
        select::{Select, SelectEvent, SelectState},
    },
    prelude::*,
    *,
};

use super::{FieldEvent, column, flagged, label_line};

/// A tick box with its label, with the id `id`.
pub struct CheckField {
    id: SharedString,
    label: SharedString,
    checked: bool,
}

impl EventEmitter<FieldEvent<bool>> for CheckField {}

impl CheckField {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked: false,
        }
    }

    /// Follows the timetable.
    pub fn sync(&mut self, checked: bool, _: &mut Window, cx: &mut Context<Self>) {
        if self.checked != checked {
            self.checked = checked;
            cx.notify();
        }
    }
}

impl Render for CheckField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Checkbox::new(self.id.clone())
            .xsmall()
            .label(self.label.clone())
            .checked(self.checked)
            .text_size(px(10.))
            .text_color(cx.theme().muted_foreground)
            .on_click(cx.listener(|_, checked: &bool, _, cx| {
                cx.emit(FieldEvent::Commit(*checked));
            }))
    }
}

type Options = SearchableVec<SharedString>;

/// A labelled list to pick one of, with the id `id` and the list's own `{id}-select`.
/// Typing in the open list narrows it. With nothing to offer it shows a hint instead,
/// with the id `{id}-empty`.
pub struct ChoiceField {
    id: SharedString,
    label: SharedString,
    empty_hint: &'static str,
    value: String,
    /// The options, led by the value if they no longer offer it.
    shown: Vec<SharedString>,
    missing: bool,
    select: Entity<SelectState<Options>>,
    _picked: Subscription,
}

impl EventEmitter<FieldEvent<String>> for ChoiceField {}

impl ChoiceField {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        empty_hint: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let select = cx.new(|cx| {
            SelectState::new(Options::new(Vec::new()), None, window, cx).searchable(true)
        });
        let picked = cx.subscribe(&select, |this, _, event: &SelectEvent<Options>, cx| {
            let SelectEvent::Confirm(picked) = event;
            if let Some(picked) = picked
                && picked.as_ref() != this.value
            {
                // why: in a browser opening the list takes the focus, so each pick is a step.
                cx.emit(FieldEvent::Blur);
                cx.emit(FieldEvent::Commit(picked.to_string()));
                cx.notify();
            }
        });
        Self {
            id: id.into(),
            label: label.into(),
            empty_hint,
            value: String::new(),
            shown: Vec::new(),
            missing: false,
            select,
            _picked: picked,
        }
    }

    /// Follows the timetable. An empty `value` is nothing chosen.
    pub fn sync(
        &mut self,
        value: &str,
        options: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // why: a value the list no longer offers stays as an option, so renaming a platform does not silently retarget the service.
        let missing = !value.is_empty() && !options.iter().any(|option| option == value);
        let shown: Vec<SharedString> = missing
            .then_some(value)
            .into_iter()
            .chain(options.iter().map(String::as_str))
            .map(|option| SharedString::from(option.to_owned()))
            .collect();
        let relisted = self.shown != shown;
        if !relisted && self.value == value {
            // why: a pick the form did not take is undone.
            let held = self.select.read(cx).selected_value();
            if held.map_or("", SharedString::as_ref) == value {
                return;
            }
        }
        value.clone_into(&mut self.value);
        self.missing = missing;
        self.shown = shown;
        let chosen = SharedString::from(value.to_owned());
        let items = relisted.then(|| Options::new(self.shown.clone()));
        self.select.update(cx, |select, cx| {
            if let Some(items) = items {
                select.set_items(items, window, cx);
            }
            select.set_selected_value(&chosen, window, cx);
        });
        cx.notify();
    }
}

impl Render for ChoiceField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let danger = theme.danger;
        let name = flagged(&self.label, self.missing);
        let body = if self.shown.is_empty() {
            div()
                .id(SharedString::from(format!("{}-empty", self.id)))
                .aria_label(self.empty_hint)
                .py_1p5()
                .italic()
                .text_size(px(10.))
                .text_color(muted)
                .child(self.empty_hint)
                .test_support()
                .into_any_element()
        } else {
            div()
                .w_full()
                .child(
                    Select::new(&self.select)
                        .id(SharedString::from(format!("{}-select", self.id)))
                        .accessibility_label(name.clone())
                        .placeholder("Choose\u{2026}")
                        .small()
                        .w_full()
                        .rounded_none()
                        .text_xs()
                        .when(self.missing, |select| select.border_color(danger)),
                )
                .into_any_element()
        };
        column(self.id.clone(), name)
            .child(label_line(self.label.clone(), cx))
            .child(body)
            .test_support()
    }
}
