//! The timetable editor's form fields, used as a person uses them.

#![cfg(test)]

mod common;

use common::{click, frame, has, start};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TestAppContext, TestSupportExt as _, VisualTestContext, Window, base, div, px,
    test::TestWindowExt as _,
};
use rail_app::{
    commands::{self, Run},
    panels::timetable::fields::{
        CellField, CheckField, ChoiceField, FieldEvent, HeadcodeField, NumberField, PickPressed,
        TextField, TimeField, WholeNumberField,
    },
};
use rail_core::timetable::{Cell, parse_sim_time};

/// Stands for a form: it notes what its fields say and, as a timetable would,
/// syncs what was committed back to them.
struct Form {
    time: Entity<TimeField>,
    number: Entity<NumberField>,
    whole: Entity<WholeNumberField>,
    text: Entity<TextField>,
    headcode: Entity<HeadcodeField>,
    check: Entity<CheckField>,
    choice: Entity<ChoiceField>,
    cell: Entity<CellField>,
    heard: Vec<String>,
    taken: Vec<String>,
    options: Vec<String>,
    focus: FocusHandle,
    _heard: Vec<Subscription>,
}

fn echo<F, T>(
    name: &'static str,
    field: &Entity<F>,
    window: &mut Window,
    cx: &mut Context<Form>,
    back: impl Fn(&Form, &mut F, T, &mut Window, &mut Context<F>) + 'static,
) -> Subscription
where
    F: EventEmitter<FieldEvent<T>> + 'static,
    T: Clone + std::fmt::Debug + 'static,
{
    cx.subscribe_in(
        field,
        window,
        move |form, field, event: &FieldEvent<T>, window, cx| {
            form.heard.push(format!("{name} {event:?}"));
            if let FieldEvent::Commit(value) = event {
                field.update(cx, |field, cx| {
                    back(form, field, value.clone(), window, cx);
                });
            }
        },
    )
}

impl Form {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let time = cx.new(|cx| TimeField::new("time", "When", window, cx));
        let number = cx.new(|cx| NumberField::new("number", "Speed", window, cx));
        let whole = cx.new(|cx| WholeNumberField::new("whole", "Count", window, cx));
        let text = cx.new(|cx| TextField::new("text", "Description", "Untitled", window, cx));
        let headcode = cx.new(|cx| HeadcodeField::new("headcode", window, cx));
        let check = cx.new(|cx| CheckField::new("check", "Warn", window, cx));
        let choice =
            cx.new(|cx| ChoiceField::new("choice", "Location", "Nothing here.", window, cx));
        let cell = cx.new(|cx| CellField::new("cell", "Exit", window, cx));
        let subscriptions = vec![
            echo("time", &time, window, cx, |_, field, v, window, cx| {
                field.sync(v, window, cx);
            }),
            echo("number", &number, window, cx, |_, field, v, window, cx| {
                field.sync(v, window, cx);
            }),
            echo("whole", &whole, window, cx, |_, field, v, window, cx| {
                field.sync(v, window, cx);
            }),
            echo(
                "text",
                &text,
                window,
                cx,
                |_, field, v: String, window, cx| {
                    field.sync(&v, window, cx);
                },
            ),
            echo(
                "headcode",
                &headcode,
                window,
                cx,
                |form, field, v: String, window, cx| field.sync(&v, &form.taken, window, cx),
            ),
            echo("check", &check, window, cx, |_, field, v, window, cx| {
                field.sync(v, window, cx);
            }),
            echo(
                "choice",
                &choice,
                window,
                cx,
                |form, field, v: String, window, cx| field.sync(&v, &form.options, window, cx),
            ),
            echo("cell", &cell, window, cx, |_, field, v, window, cx| {
                field.sync(v, false, window, cx);
            }),
            cx.subscribe(&cell, |form, _, _: &PickPressed, _| {
                form.heard.push("pick".to_owned());
            }),
        ];
        Self {
            time,
            number,
            whole,
            text,
            headcode,
            check,
            choice,
            cell,
            heard: Vec::new(),
            taken: vec!["1A02".to_owned()],
            options: (1..=40).map(|n| format!("Platform {n}")).collect(),
            focus: cx.focus_handle(),
            _heard: subscriptions,
        }
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .key_context(commands::CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|form, run: &Run, _, _| {
                form.heard.push(format!("run {:?}", run.0));
            }))
            .child(
                div()
                    .w(px(350.))
                    .flex()
                    .flex_col()
                    .child(self.time.clone())
                    .child(self.number.clone())
                    .child(self.whole.clone())
                    .child(self.text.clone())
                    .child(self.headcode.clone())
                    .child(self.check.clone())
                    .child(self.choice.clone())
                    .child(self.cell.clone())
                    .child(div().id("outside").h(px(40.)).test_support()),
            )
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Form>, &mut VisualTestContext) {
    start(cx);
    let built = std::rc::Rc::new(std::cell::RefCell::new(None));
    let out = built.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let form = cx.new(|cx| Form::new(window, cx));
        *out.borrow_mut() = Some(form.clone());
        base::Root::new(form, window, cx)
    });
    let form = built.borrow_mut().take().unwrap();
    // why: a box is only told it has been left in the window in front.
    cx.update(|window, _| window.activate_window());
    frame(cx);
    (form, cx)
}

/// Does something to the form as a change from elsewhere would.
fn change(
    form: &Entity<Form>,
    cx: &mut VisualTestContext,
    act: impl FnOnce(&mut Form, &mut Window, &mut Context<Form>),
) {
    cx.update(|window, cx| form.update(cx, |form, cx| act(form, window, cx)));
    frame(cx);
}

fn heard(form: &Entity<Form>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| form.update(cx, |form, _| std::mem::take(&mut form.heard)))
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    frame(cx);
}

/// Types one key after another.
fn write(text: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(text);
    frame(cx);
}

fn replace(id: &'static str, text: &str, cx: &mut VisualTestContext) {
    click(id, cx);
    keys("cmd-a backspace", cx);
    write(text, cx);
}

fn label(id: &'static str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

macro_rules! text {
    ($form:expr, $field:ident, $cx:expr) => {
        $cx.read(|cx| $form.read(cx).$field.read(cx).text(cx))
    };
}

fn sync_time(form: &Entity<Form>, time: &str, cx: &mut VisualTestContext) {
    let time = parse_sim_time(time).unwrap();
    change(form, cx, |form, window, cx| {
        form.time
            .update(cx, |field, cx| field.sync(time, window, cx));
    });
}

fn sync_number(form: &Entity<Form>, value: f64, cx: &mut VisualTestContext) {
    change(form, cx, |form, window, cx| {
        form.number
            .update(cx, |field, cx| field.sync(value, window, cx));
    });
}

#[gpui_kit::test]
fn a_time_shows_formatted_and_follows_a_new_value(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    sync_time(&form, "06:30", cx);
    assert_eq!(text!(form, time, cx), "06:30");
    assert!(heard(&form, cx).is_empty());

    click("time", cx);
    keys("end backspace", cx);
    assert_eq!(text!(form, time, cx), "06:3");
    assert_eq!(label("time", cx), "When, invalid");
    assert!(heard(&form, cx).is_empty());

    sync_time(&form, "06:30", cx);
    assert_eq!(text!(form, time, cx), "06:3");

    sync_time(&form, "07:15", cx);
    assert_eq!(text!(form, time, cx), "07:15");
    assert_eq!(label("time", cx), "When");
    assert!(heard(&form, cx).is_empty());
}

#[gpui_kit::test]
fn a_time_without_its_zero_is_written_out_once_the_box_is_left(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    replace("time", "6:30", cx);
    assert_eq!(heard(&form, cx), ["time Commit(23400.0)"]);
    assert_eq!(text!(form, time, cx), "6:30");

    click("outside", cx);
    assert_eq!(text!(form, time, cx), "06:30");
    assert_eq!(heard(&form, cx), ["time Blur"]);
}

#[gpui_kit::test]
fn a_number_shows_and_follows_a_new_value(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    sync_number(&form, 5.0, cx);
    assert_eq!(text!(form, number, cx), "5");

    replace("number", "", cx);
    assert_eq!(text!(form, number, cx), "");
    assert!(heard(&form, cx).is_empty());

    sync_number(&form, 5.0, cx);
    assert_eq!(text!(form, number, cx), "");

    sync_number(&form, 9.0, cx);
    assert_eq!(text!(form, number, cx), "9");
    assert!(heard(&form, cx).is_empty());
}

#[gpui_kit::test]
fn what_is_typed_comes_back_without_moving_the_caret(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    sync_number(&form, 15.0, cx);
    click("number", cx);
    keys("end left", cx);
    write(".", cx);
    write("2", cx);
    assert_eq!(text!(form, number, cx), "1.25");
    assert_eq!(
        heard(&form, cx),
        ["number Commit(1.5)", "number Commit(1.25)"]
    );

    replace("number", "2.", cx);
    assert_eq!(text!(form, number, cx), "2.");
    write("5", cx);
    assert_eq!(text!(form, number, cx), "2.5");

    replace("text", "Ashfield", cx);
    keys("home right", cx);
    write("xy", cx);
    assert_eq!(text!(form, text, cx), "Axyshfield");
}

#[gpui_kit::test]
fn an_undo_from_elsewhere_changes_the_text_and_commits_nothing(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    replace("text", "Fast", cx);
    assert_eq!(heard(&form, cx).last().unwrap(), "text Commit(\"Fast\")");

    change(&form, cx, |form, window, cx| {
        form.text
            .update(cx, |field, cx| field.sync("Slow", window, cx));
    });
    assert_eq!(text!(form, text, cx), "Slow");
    assert!(heard(&form, cx).is_empty());

    sync_time(&form, "08:00", cx);
    replace("time", "09:00", cx);
    sync_time(&form, "08:00", cx);
    assert_eq!(text!(form, time, cx), "08:00");
}

#[gpui_kit::test]
fn a_whole_number_refuses_a_fraction(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    replace("whole", "1.5", cx);
    // "1." still reads as 1; the half typed after it does not count.
    assert_eq!(heard(&form, cx), ["whole Commit(1)", "whole Commit(1)"]);
    assert_eq!(text!(form, whole, cx), "1.5");
    assert_eq!(label("whole", cx), "Count, invalid");

    replace("whole", "12", cx);
    assert_eq!(heard(&form, cx).last().unwrap(), "whole Commit(12)");
    assert_eq!(label("whole", cx), "Count");
}

#[gpui_kit::test]
fn a_headcode_another_service_has_is_flagged_and_put_back_on_leaving(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    change(&form, cx, |form, window, cx| {
        let taken = form.taken.clone();
        form.headcode
            .update(cx, |field, cx| field.sync("1B10", &taken, window, cx));
    });
    click("headcode", cx);
    keys("end backspace backspace backspace", cx);
    write("A02", cx);
    assert_eq!(text!(form, headcode, cx), "1A02");
    assert_eq!(
        label("headcode-error", cx),
        "Another service has this headcode."
    );
    assert_eq!(label("headcode", cx), "Headcode, invalid");
    assert_eq!(heard(&form, cx).last().unwrap(), "headcode Commit(\"1A0\")");

    click("outside", cx);
    assert_eq!(text!(form, headcode, cx), "1B10");
    assert!(!has("headcode-error", cx));
    assert_eq!(
        heard(&form, cx),
        ["headcode Commit(\"1B10\")", "headcode Blur"]
    );
}

#[gpui_kit::test]
fn a_headcode_stops_at_eight_but_shows_a_longer_one(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    replace("headcode", "123456789", cx);
    assert_eq!(text!(form, headcode, cx), "12345678");

    change(&form, cx, |form, window, cx| {
        form.headcode
            .update(cx, |field, cx| field.sync("ABCDEFGHIJ", &[], window, cx));
    });
    assert_eq!(text!(form, headcode, cx), "ABCDEFGHIJ");
    click("headcode", cx);
    keys("end", cx);
    write("K", cx);
    assert_eq!(text!(form, headcode, cx), "ABCDEFGHIJ");
    keys("backspace", cx);
    assert_eq!(text!(form, headcode, cx), "ABCDEFGHI");
}

#[gpui_kit::test]
fn a_tick_commits_and_follows_the_value(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    click("check", cx);
    assert_eq!(heard(&form, cx), ["check Commit(true)"]);
    click("check", cx);
    assert_eq!(heard(&form, cx), ["check Commit(false)"]);
}

fn sync_choice(form: &Entity<Form>, value: &str, cx: &mut VisualTestContext) {
    change(form, cx, |form, window, cx| {
        let options = form.options.clone();
        form.choice
            .update(cx, |field, cx| field.sync(value, &options, window, cx));
    });
}

fn chosen(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, _| window.find("choice-select").value().map(str::to_owned))
}

#[gpui_kit::test]
fn a_choice_is_made_by_keyboard_among_many(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    sync_choice(&form, "Platform 2", cx);
    assert_eq!(chosen(cx).as_deref(), Some("Platform 2"));
    assert!(heard(&form, cx).is_empty());

    click("choice-select", cx);
    write("form 37", cx);
    keys("down enter", cx);
    assert_eq!(
        heard(&form, cx),
        ["choice Blur", "choice Commit(\"Platform 37\")"]
    );
    assert_eq!(chosen(cx).as_deref(), Some("Platform 37"));

    // The list has the focus again, so it opens and moves by keys alone.
    keys("down down enter", cx);
    assert_eq!(
        heard(&form, cx).last().unwrap(),
        "choice Commit(\"Platform 38\")"
    );

    sync_choice(&form, "Platform 1", cx);
    assert_eq!(chosen(cx).as_deref(), Some("Platform 1"));
    assert!(heard(&form, cx).is_empty());
}

#[gpui_kit::test]
fn a_choice_no_longer_offered_stays_and_is_flagged(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    sync_choice(&form, "Old Platform", cx);
    assert_eq!(chosen(cx).as_deref(), Some("Old Platform"));
    assert_eq!(label("choice", cx), "Location, invalid");

    change(&form, cx, |form, _, _| form.options.clear());
    sync_choice(&form, "", cx);
    assert_eq!(label("choice-empty", cx), "Nothing here.");
    assert!(!has("choice-select", cx));
    assert!(heard(&form, cx).is_empty());
}

fn sync_cell(form: &Entity<Form>, gx: i32, picking: bool, cx: &mut VisualTestContext) {
    change(form, cx, |form, window, cx| {
        form.cell.update(cx, |field, cx| {
            field.sync(Cell { gx, gy: 4 }, picking, window, cx);
        });
    });
}

#[gpui_kit::test]
fn a_cell_is_typed_or_picked(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    sync_cell(&form, 3, false, cx);
    let shown = |x: &str| (SharedString::from(x.to_owned()), SharedString::from("4"));
    assert_eq!(text!(form, cell, cx), shown("3"));
    assert_eq!(label("cell-pick", cx), "Pick Exit on the map");

    replace("cell-x", "12", cx);
    assert_eq!(
        heard(&form, cx).last().unwrap(),
        "cell Commit(Cell { gx: 12, gy: 4 })"
    );

    for bad in ["1.5", "3000000000"] {
        click("cell-x", cx);
        keys("cmd-a", cx);
        write(bad, cx);
        assert_eq!(label("cell-x", cx), "Exit x, invalid", "{bad}");
        assert_eq!(text!(form, cell, cx), shown(bad));
    }
    heard(&form, cx);

    // A cleared box is a 0, as in the web app.
    replace("cell-x", "", cx);
    assert_eq!(text!(form, cell, cx), shown("0"));
    assert_eq!(
        heard(&form, cx).last().unwrap(),
        "cell Commit(Cell { gx: 0, gy: 4 })"
    );

    click("cell-pick", cx);
    assert!(heard(&form, cx).contains(&"pick".to_owned()));
    sync_cell(&form, 7, true, cx);
    assert_eq!(text!(form, cell, cx), shown("7"));
    assert_eq!(label("cell-pick", cx), "Click the map to set Exit");
    cx.update(|window, _| {
        let button = window.find("cell-pick");
        assert_eq!(button.checked(), Some(true));
    });
}

#[gpui_kit::test]
fn keys_typed_into_a_box_are_not_shortcuts_but_escape_still_is(cx: &mut TestAppContext) {
    let (form, cx) = open(cx);
    click("text", cx);
    write("g2", cx);
    assert_eq!(
        heard(&form, cx),
        ["text Commit(\"g\")", "text Commit(\"g2\")"]
    );

    keys("escape", cx);
    assert_eq!(heard(&form, cx), ["run Key(Escape)"]);
    assert_eq!(text!(form, text, cx), "g2");
}
