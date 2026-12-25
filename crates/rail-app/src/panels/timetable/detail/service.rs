//! A service's headcode, description, train and repeats.

use std::sync::Arc;

use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_core::{
    map::RailMap,
    timetable::{
        Repeat, Service, TrainSpec, create_default_train_spec, creates_train, is_start_action,
    },
};
use rail_editor::{Editor, timetable::TimetableEditor};

use crate::panels::timetable::fields::{
    FieldEvent, HeadcodeField, NumberField, TextField, WholeNumberField,
};

type SpecGet = fn(&TrainSpec) -> f64;
type SpecSet = fn(&mut TrainSpec, f64);

const SPEC_FIELDS: [(&str, &str, SpecGet, SpecSet); 6] = [
    (
        "train-start",
        "Start (km/h)",
        |spec| spec.start_speed_kmh,
        |spec, n| spec.start_speed_kmh = n,
    ),
    (
        "train-max",
        "Max (km/h)",
        |spec| spec.max_speed_kmh,
        |spec, n| spec.max_speed_kmh = n,
    ),
    (
        "train-mass",
        "Mass (t)",
        |spec| spec.mass_tonnes,
        |spec, n| spec.mass_tonnes = n,
    ),
    (
        "train-brake",
        "Brake (t)",
        |spec| spec.brake_force_tonnes,
        |spec, n| spec.brake_force_tonnes = n,
    ),
    (
        "train-power",
        "Power (kW)",
        |spec| spec.power_kw,
        |spec, n| spec.power_kw = n,
    ),
    (
        "train-signaller",
        "Signaller (km/h)",
        |spec| spec.signaller_speed_kmh.unwrap_or(0.0),
        |spec, n| spec.signaller_speed_kmh = (n > 0.0).then_some(n),
    ),
];

struct TrainFields {
    fields: Vec<(Entity<NumberField>, SpecGet)>,
    _typed: Vec<Subscription>,
}

struct RepeatFields {
    interval: Entity<NumberField>,
    increment: Entity<WholeNumberField>,
    count: Entity<WholeNumberField>,
    _typed: [Subscription; 3],
}

/// The boxes of one service, which every write goes to.
pub(super) struct ServiceForm {
    timetable: Entity<TimetableEditor>,
    railway: Entity<Editor>,
    reference: String,
    headcode: Option<Entity<HeadcodeField>>,
    description: Option<Entity<TextField>>,
    train: Option<TrainFields>,
    unused_train: bool,
    repeat: Option<RepeatFields>,
    typed: Vec<Subscription>,
}

impl ServiceForm {
    pub(super) fn new(
        timetable: Entity<TimetableEditor>,
        railway: Entity<Editor>,
        reference: String,
    ) -> Self {
        Self {
            timetable,
            railway,
            reference,
            headcode: None,
            description: None,
            train: None,
            unused_train: false,
            repeat: None,
            typed: Vec::new(),
        }
    }

    pub(super) fn sync(
        &mut self,
        service: &Service,
        taken: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        service.reference.clone_into(&mut self.reference);
        let headcode = match &self.headcode {
            Some(field) => field.clone(),
            None => self.make_headcode(window, cx),
        };
        headcode.update(cx, |field, cx| {
            field.sync(&service.reference, taken, window, cx);
        });
        let description = match &self.description {
            Some(field) => field.clone(),
            None => self.make_description(window, cx),
        };
        description.update(cx, |field, cx| {
            field.sync(
                service.description.as_deref().unwrap_or_default(),
                window,
                cx,
            );
        });
        self.sync_train(service, window, cx);
        self.sync_repeat(service.repeat, window, cx);
        cx.notify();
    }

    fn make_headcode(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<HeadcodeField> {
        let field = cx.new(|cx| HeadcodeField::new("headcode", window, cx));
        let typed = cx.subscribe(&field, |this, _, event: &FieldEvent<String>, cx| {
            this.on_field(event, cx, |timetable, reference, renamed, map| {
                timetable.set_reference(reference, renamed, Some(map));
            });
        });
        self.typed.push(typed);
        self.headcode = Some(field.clone());
        field
    }

    fn make_description(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextField> {
        let field = cx.new(|cx| {
            TextField::new(
                "description",
                "Description",
                "Ashfield to Barton",
                window,
                cx,
            )
        });
        let typed = cx.subscribe(&field, |this, _, event: &FieldEvent<String>, cx| {
            this.on_field(event, cx, |timetable, reference, text, map| {
                timetable.set_description(reference, text, Some(map));
            });
        });
        self.typed.push(typed);
        self.description = Some(field.clone());
        field
    }

    fn on_field<T>(
        &mut self,
        event: &FieldEvent<T>,
        cx: &mut Context<Self>,
        write: impl FnOnce(&mut TimetableEditor, &str, &T, &RailMap),
    ) {
        match event {
            FieldEvent::Commit(value) => {
                self.edit(cx, |timetable, reference, map| {
                    write(timetable, reference, value, map);
                });
            }
            FieldEvent::Blur => self.blur(cx),
        }
    }

    fn blur(&self, cx: &mut Context<Self>) {
        self.timetable
            .update(cx, |timetable, _| timetable.end_field_edit());
    }

    fn edit(
        &self,
        cx: &mut Context<Self>,
        write: impl FnOnce(&mut TimetableEditor, &str, &RailMap),
    ) {
        let map = Arc::clone(self.railway.read(cx).map());
        self.timetable.update(cx, |timetable, cx| {
            write(timetable, &self.reference, &map);
            cx.notify();
        });
    }

    /// Writes a change to the train, starting from the default when there is none.
    fn edit_train(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut TrainSpec)) {
        self.edit(cx, |timetable, reference, map| {
            let services = &timetable.timetable().services;
            let Some(service) = services.iter().find(|s| s.reference == reference) else {
                return;
            };
            let mut spec = service.train.unwrap_or_else(create_default_train_spec);
            change(&mut spec);
            timetable.set_train(reference, Some(spec), Some(map));
        });
    }

    fn edit_repeat(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Repeat)) {
        self.edit(cx, |timetable, reference, map| {
            let services = &timetable.timetable().services;
            let Some(mut repeat) = services
                .iter()
                .find(|s| s.reference == reference)
                .and_then(|s| s.repeat)
            else {
                return;
            };
            change(&mut repeat);
            timetable.set_repeat(reference, Some(repeat), Some(map));
        });
    }

    fn sync_train(&mut self, service: &Service, window: &mut Window, cx: &mut Context<Self>) {
        // why: a follow-on service inherits its train, so showing a spec would invite values the engine ignores.
        let needed = service
            .actions
            .first()
            .is_some_and(|first| is_start_action(first) && creates_train(first));
        self.unused_train = !needed && service.train.is_some();
        if !needed {
            self.train = None;
            return;
        }
        if self.train.is_none() {
            self.train = Some(Self::make_train(window, cx));
        }
        let spec = service.train.unwrap_or_else(create_default_train_spec);
        if let Some(train) = &self.train {
            for (field, get) in &train.fields {
                field.update(cx, |field, cx| field.sync(get(&spec), window, cx));
            }
        }
    }

    fn make_train(window: &mut Window, cx: &mut Context<Self>) -> TrainFields {
        let mut fields = Vec::new();
        let mut typed = Vec::new();
        for (id, label, get, set) in SPEC_FIELDS {
            let field = cx.new(|cx| NumberField::new(id, label, window, cx));
            typed.push(cx.subscribe(
                &field,
                move |this: &mut Self, _, event: &FieldEvent<f64>, cx| match event {
                    FieldEvent::Commit(n) => this.edit_train(cx, |spec| set(spec, *n)),
                    FieldEvent::Blur => this.blur(cx),
                },
            ));
            fields.push((field, get));
        }
        TrainFields {
            fields,
            _typed: typed,
        }
    }

    fn sync_repeat(&mut self, repeat: Option<Repeat>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repeat) = repeat else {
            self.repeat = None;
            return;
        };
        if self.repeat.is_none() {
            self.repeat = Some(Self::make_repeat(window, cx));
        }
        if let Some(fields) = &self.repeat {
            fields.interval.update(cx, |field, cx| {
                field.sync(repeat.interval_minutes, window, cx);
            });
            fields.increment.update(cx, |field, cx| {
                field.sync(repeat.headcode_increment, window, cx);
            });
            fields
                .count
                .update(cx, |field, cx| field.sync(repeat.count, window, cx));
        }
    }

    fn make_repeat(window: &mut Window, cx: &mut Context<Self>) -> RepeatFields {
        let interval =
            cx.new(|cx| NumberField::new("repeat-interval", "Interval (min)", window, cx));
        let increment =
            cx.new(|cx| WholeNumberField::new("repeat-increment", "Headcode +", window, cx));
        let count = cx.new(|cx| WholeNumberField::new("repeat-count", "Count", window, cx));
        let typed = [
            cx.subscribe(
                &interval,
                |this: &mut Self, _, event: &FieldEvent<f64>, cx| match event {
                    FieldEvent::Commit(n) => this.edit_repeat(cx, |r| r.interval_minutes = *n),
                    FieldEvent::Blur => this.blur(cx),
                },
            ),
            cx.subscribe(
                &increment,
                |this: &mut Self, _, event: &FieldEvent<i64>, cx| match event {
                    FieldEvent::Commit(n) => this.edit_repeat(cx, |r| r.headcode_increment = *n),
                    FieldEvent::Blur => this.blur(cx),
                },
            ),
            cx.subscribe(
                &count,
                |this: &mut Self, _, event: &FieldEvent<i64>, cx| match event {
                    FieldEvent::Commit(n) => this.edit_repeat(cx, |r| r.count = *n),
                    FieldEvent::Blur => this.blur(cx),
                },
            ),
        ];
        RepeatFields {
            interval,
            increment,
            count,
            _typed: typed,
        }
    }

    fn set_repeat(&self, repeat: Option<Repeat>, cx: &mut Context<Self>) {
        self.edit(cx, |timetable, reference, map| {
            timetable.set_repeat(reference, repeat, Some(map));
        });
    }

    fn render_repeat(&self, cx: &mut Context<Self>) -> Div {
        let Some(fields) = &self.repeat else {
            let add = Button::new("repeat-add")
                .outline()
                .xsmall()
                .icon(Lucide::Plus)
                .label("Add repeat")
                .on_click(cx.listener(|this, _, _, cx| {
                    let repeat = Repeat {
                        interval_minutes: 30.0,
                        headcode_increment: 1,
                        count: 1,
                    };
                    this.set_repeat(Some(repeat), cx);
                }));
            return bar("Repeat", add, cx);
        };
        let remove = Button::new("repeat-remove")
            .ghost()
            .xsmall()
            .label("Remove repeat")
            .on_click(cx.listener(|this, _, _, cx| this.set_repeat(None, cx)));
        group("Repeat", cx)
            .child(
                grid()
                    .child(fields.interval.clone())
                    .child(fields.increment.clone())
                    .child(fields.count.clone()),
            )
            .child(div().mt_1p5().flex().justify_end().child(remove))
    }
}

/// A boxed row of a caption and a button.
fn bar(caption: &'static str, button: Button, cx: &App) -> Div {
    div()
        .mt_2()
        .flex()
        .items_center()
        .justify_between()
        .border_1()
        .border_color(cx.theme().border)
        .px_2()
        .py_1()
        .child(
            div()
                .text_size(px(10.))
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(button)
}

fn group(caption: &'static str, cx: &App) -> Div {
    div()
        .mt_2()
        .border_1()
        .border_color(cx.theme().border)
        .p_2()
        .child(
            div()
                .mb_1()
                .text_size(px(10.))
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
}

fn grid() -> Div {
    div().grid().grid_cols(3).gap_1p5()
}

impl Render for ServiceForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let identity = div()
            .flex()
            .items_start()
            .gap_2()
            .child(
                div()
                    .w(px(112.))
                    .flex_none()
                    .children(self.headcode.clone()),
            )
            .child(div().flex_1().min_w_0().children(self.description.clone()));
        let train = self.train.as_ref().map(|train| {
            group("Train", cx).child(grid().children(train.fields.iter().map(|(f, _)| f.clone())))
        });
        let unused = self.unused_train.then(|| {
            let remove = Button::new("train-remove")
                .outline()
                .xsmall()
                .label("Remove train type")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.edit(cx, |timetable, reference, map| {
                        timetable.set_train(reference, None, Some(map));
                    });
                }));
            // why: kept until the author removes it, since a reversed service, or one given the wrong kind of start, may still need it.
            bar("Train type, not used by this start", remove, cx)
        });
        div()
            .children([Some(identity), train, unused].into_iter().flatten())
            .child(self.render_repeat(cx))
    }
}
