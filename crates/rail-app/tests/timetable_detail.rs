//! The timetable editor's detail column: a service, a comment and the tools.

#![cfg(test)]

mod detail_window;

use detail_window::{Page, common::frame, open, open_sized, parse, weekday};
use gpui_kit::TestAppContext;
use rail_core::timetable::TrainSpec;
use serde_json::{Value, json};

fn refs(page: &mut Page<'_>) -> Vec<String> {
    page.read(|t| {
        let services = &t.timetable().services;
        services.iter().map(|s| s.reference.clone()).collect()
    })
}

fn selected(page: &mut Page<'_>) -> Option<String> {
    page.read(|t| t.selected_ref().map(str::to_owned))
}

#[gpui_kit::test]
fn it_prompts_for_a_service(cx: &mut TestAppContext) {
    let mut page = open(json!({ "version": 1, "startTime": 0, "services": [] }), cx);
    assert_eq!(
        page.label("detail-empty"),
        "No services yet. Add one to begin."
    );
    page.change(|t| {
        t.add_service(None, None);
        t.select_service(None, None);
    });
    assert_eq!(page.label("detail-empty"), "Choose a service on the left.");
}

#[gpui_kit::test]
fn a_services_headcode_and_description_are_edited(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", None);
    assert_eq!(page.value("headcode"), "1A01");
    assert_eq!(page.value("description"), "Ashfield to Barton");

    page.replace("description", "Coton");
    assert_eq!(page.service(0)["description"], "Coton");

    // Renaming keeps the same box, with the focus and the caret, through every keystroke.
    page.click("headcode");
    page.keys("end backspace backspace");
    assert_eq!(refs(&mut page), ["1A", "2B01", "3C01"]);
    page.write("7");
    page.write("7");
    assert_eq!(refs(&mut page), ["1A77", "2B01", "3C01"]);
    assert_eq!(selected(&mut page).as_deref(), Some("1A77"));

    // An undo from elsewhere is followed, and the box stays where it is.
    page.change(|t| t.undo(None));
    assert_eq!(selected(&mut page).as_deref(), Some("1A01"));
    page.write("9");
    assert_eq!(refs(&mut page)[0], "1A019");
}

#[gpui_kit::test]
fn a_field_takes_an_undo_and_each_visit_is_one_step(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", None);
    page.replace("description", "Lo");
    page.click("headcode");
    page.click("description");
    page.keys("end");
    page.write("cal");
    assert_eq!(page.service(0)["description"], "Local");
    page.change(|t| t.undo(None));
    assert_eq!(page.service(0)["description"], "Lo");
    assert_eq!(page.value("description"), "Lo");
    page.change(|t| t.undo(None));
    assert_eq!(page.value("description"), "Ashfield to Barton");
    assert!(!page.read(|t| t.can_undo()));
}

#[gpui_kit::test]
fn a_clashing_headcode_goes_back_on_the_service_it_was_typed_for(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", None);
    page.click("headcode");
    page.keys("cmd-a backspace");
    page.write("2B01");
    assert_eq!(
        page.label("headcode-error"),
        "Another service has this headcode."
    );
    assert_eq!(refs(&mut page), ["2B0", "2B01", "3C01"]);

    page.select("3C01", None);
    frame(page.cx);
    assert_eq!(refs(&mut page), ["1A01", "2B01", "3C01"]);
    assert_eq!(selected(&mut page).as_deref(), Some("3C01"));
    assert_eq!(page.value("headcode"), "3C01");
    assert!(!page.has("headcode-error"));
}

#[gpui_kit::test]
fn another_service_gets_boxes_of_its_own(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", None);
    page.click("train-max");
    page.keys("cmd-a backspace");
    page.select("3C01", None);
    page.select("1A01", None);
    assert_eq!(page.value("train-max"), "120");

    page.change(|t| t.remove_service("1A01", None, None));
    assert_eq!(page.label("detail-empty"), "Choose a service on the left.");

    // A load under the same headcode is another timetable.
    page.select("2B01", None);
    let other = parse(weekday());
    page.change(|t| {
        t.load(other, None);
        t.select_service(Some("2B01"), None);
    });
    assert_eq!(page.value("headcode"), "2B01");
}

#[gpui_kit::test]
fn a_train_is_edited_only_where_one_is_made(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", None);
    let fields = [
        ("train-start", "Start (km/h)", "startSpeedKmh", "5", "0"),
        ("train-max", "Max (km/h)", "maxSpeedKmh", "160", "120"),
        ("train-mass", "Mass (t)", "massTonnes", "300", "200"),
        ("train-brake", "Brake (t)", "brakeForceTonnes", "90", "100"),
        ("train-power", "Power (kW)", "powerKw", "900", "2000"),
        (
            "train-signaller",
            "Signaller (km/h)",
            "signallerSpeedKmh",
            "40",
            "0",
        ),
    ];
    for (id, label, key, typed, was) in fields {
        assert_eq!(page.label(id), label);
        assert_eq!(page.value(id), was, "{id}");
        page.replace(id, typed);
        let spec: TrainSpec = serde_json::from_value(page.service(0)["train"].clone()).unwrap();
        let held = serde_json::to_value(spec).unwrap();
        assert_eq!(held[key].as_f64(), typed.parse().ok(), "{id}");
    }
    page.replace("train-signaller", "0");
    assert_eq!(page.service(0)["train"].get("signallerSpeedKmh"), None);

    page.select("2B01", None);
    assert!(!page.has("train-max"));
    assert!(!page.has("train-remove"));
}

#[gpui_kit::test]
fn a_train_that_is_not_used_can_be_removed(cx: &mut TestAppContext) {
    let mut document = weekday();
    document["services"][1]["train"] = document["services"][0]["train"].clone();
    let mut page = open(document, cx);
    page.select("2B01", None);
    assert!(!page.has("train-max"));
    page.click("train-remove");
    assert_eq!(page.service(1).get("train"), None);
    assert!(!page.has("train-remove"));
}

#[gpui_kit::test]
fn a_repeat_is_added_edited_and_removed(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", None);
    assert!(!page.has("repeat-interval"));
    page.click("repeat-add");
    assert_eq!(
        page.service(0)["repeat"],
        json!({ "intervalMinutes": 30.0, "headcodeIncrement": 1, "count": 1 })
    );
    assert_eq!(page.label("repeat-interval"), "Interval (min)");
    assert_eq!(page.label("repeat-increment"), "Headcode +");
    assert_eq!(page.label("repeat-count"), "Count");
    page.replace("repeat-interval", "20");
    page.replace("repeat-increment", "2");
    page.replace("repeat-count", "3");
    assert_eq!(
        page.service(0)["repeat"],
        json!({ "intervalMinutes": 20.0, "headcodeIncrement": 2, "count": 3 })
    );
    page.click("repeat-remove");
    assert_eq!(page.service(0).get("repeat"), None);
    assert!(!page.has("repeat-count"));
}

fn start_time(page: &mut Page<'_>) -> Value {
    page.action(1, 0)["time"].clone()
}

#[gpui_kit::test]
fn times_are_shifted_and_a_refusal_lasts_until_something_changes(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("2B01", None);
    assert_eq!(
        page.hint("shift-later"),
        "Move every time in this service later"
    );
    page.replace("shift-minutes", "12");
    page.click("shift-later");
    assert_eq!(start_time(&mut page), json!(25920.0));
    page.click("shift-earlier");
    assert_eq!(start_time(&mut page), json!(25200.0));

    for bad in ["", "0", "-5", "1.5"] {
        page.replace("shift-minutes", bad);
        assert!(page.disabled("shift-earlier"), "{bad:?}");
        assert!(page.disabled("shift-later"), "{bad:?}");
        assert_eq!(page.label("shift-minutes"), "Minutes to shift by, invalid");
    }

    page.replace("shift-minutes", "421");
    page.click("shift-earlier");
    assert_eq!(
        page.label("shift-problem"),
        "Nothing moved: 07:00 would fall outside 00:00 to 95:59."
    );
    assert_eq!(start_time(&mut page), json!(25200.0));
    page.select("1A01", None);
    assert!(!page.has("shift-problem"));

    page.select("2B01", None);
    page.click("shift-earlier");
    assert!(page.has("shift-problem"));
    page.replace("shift-minutes", "420");
    page.click("shift-earlier");
    assert!(!page.has("shift-problem"));
    assert_eq!(start_time(&mut page), json!(0.0));
}

#[gpui_kit::test]
fn a_service_is_reversed_or_says_why_not(cx: &mut TestAppContext) {
    let mut document = weekday();
    document["services"].as_array_mut().unwrap().truncate(1);
    let mut page = open(document.clone(), cx);
    page.select("1A01", None);
    assert!(page.hint("reverse").contains("00:00"));
    page.click("reverse");
    assert_eq!(refs(&mut page), ["1A01", "1A02"]);
    assert_eq!(selected(&mut page).as_deref(), Some("1A02"));
    assert_eq!(page.value("headcode"), "1A02");

    let other = parse(weekday());
    page.change(|t| t.load(other, None));
    for (reference, reason) in [
        ("2B01", "Fix this service's problems before reversing it"),
        (
            "3C01",
            "Only a service with two or more actions can be reversed",
        ),
    ] {
        page.select(reference, None);
        assert!(page.disabled("reverse"));
        assert_eq!(page.hint("reverse"), reason);
    }
}

fn pair(linked_count: i64) -> Value {
    let mut document = weekday();
    let repeat = json!({ "intervalMinutes": 30, "headcodeIncrement": 2, "count": 2 });
    let mut first = document["services"][0].clone();
    let actions = first["actions"].as_array_mut().unwrap();
    actions.pop();
    actions.push(json!({ "kind": "finishNewService", "time": 25200, "nextRef": "2B01" }));
    first["repeat"] = repeat.clone();
    let mut linked = repeat;
    linked["count"] = json!(linked_count);
    document["services"] = json!([
        first,
        {
            "ref": "2B01",
            "repeat": linked,
            "actions": [
                { "kind": "startNewService", "time": 25200, "fromRef": "1A01" },
                { "kind": "finishRemainHere" }
            ]
        }
    ]);
    document
}

#[gpui_kit::test]
fn expanding_repeats_asks_first(cx: &mut TestAppContext) {
    let mut page = open(pair(2), cx);
    page.select("2B01", None);
    let before = page.saved();
    page.click("expand");
    assert_eq!(
        page.label("expand-question"),
        "2B01 and 1 linked service will become 6 services."
    );
    assert_eq!(page.hint("expand-confirm"), "Undo brings the repeats back");
    page.click("expand-cancel");
    assert!(!page.has("expand-question"));
    assert!(page.focused("expand"));
    assert_eq!(page.saved(), before);

    page.click("expand");
    page.select("1A01", None);
    assert!(!page.has("expand-question"));
    page.select("2B01", None);
    page.click("expand");
    page.click("expand-confirm");
    assert_eq!(
        refs(&mut page),
        ["1A01", "1A03", "1A05", "2B01", "2B03", "2B05"]
    );
    assert_eq!(selected(&mut page).as_deref(), Some("2B01"));
    assert!(!page.has("expand-question"));
    assert!(page.focused("expand"));
    assert_eq!(page.hint("expand"), "This service does not repeat");
    page.click("expand");
    assert!(!page.has("expand-question"));
}

#[gpui_kit::test]
fn expanding_repeats_says_why_it_cannot(cx: &mut TestAppContext) {
    let mut page = open(pair(1), cx);
    page.select("1A01", None);
    assert_eq!(
        page.hint("expand"),
        "2B01 is linked to these repeats but does not repeat in the same way"
    );
    page.click("expand");
    assert!(!page.has("expand-question"));

    let mut broken = pair(2);
    broken["services"].as_array_mut().unwrap().truncate(1);
    let broken = parse(broken);
    page.change(|t| {
        t.load(broken, None);
        t.select_service(Some("1A01"), None);
    });
    assert_eq!(
        page.hint("expand"),
        "Fix the timetable's problems before expanding repeats"
    );
}

#[gpui_kit::test]
fn repeats_too_many_to_write_out_are_not_expanded(cx: &mut TestAppContext) {
    let mut document = pair(2);
    for service in document["services"].as_array_mut().unwrap() {
        // why: two linked services of 10,001 runs each.
        service["repeat"] =
            json!({ "intervalMinutes": 5, "headcodeIncrement": 0, "count": 10_000 });
    }
    let mut page = open(document, cx);
    page.select("1A01", None);
    assert_eq!(page.value("repeat-count"), "10000");
    assert_eq!(
        page.hint("expand"),
        "Expanding would give more than 20,000 services"
    );
    page.click("expand");
    assert!(!page.has("expand-question"));
}

#[gpui_kit::test]
fn a_comment_is_edited_apart_from_the_services(cx: &mut TestAppContext) {
    let mut document = weekday();
    document["comments"] = json!([{ "text": "Down trains", "above": 1 }]);
    let mut page = open(document, cx);
    page.change(|t| t.select_comment(0));
    assert_eq!(page.label("comment"), "Comment");
    assert!(!page.has("headcode"));
    assert_eq!(page.value("comment"), "Down trains");
    page.replace("comment", "Up");
    assert_eq!(page.saved()["comments"][0]["text"], "Up");
    page.change(|t| t.undo(None));
    assert_eq!(page.value("comment"), "Down trains");

    page.select("2B01", None);
    assert!(!page.has("comment"));
    assert!(page.has("description"));
}

#[gpui_kit::test]
fn a_long_description_leaves_every_button_inside(cx: &mut TestAppContext) {
    let mut document = weekday();
    let long = "A very long description of what happens ".repeat(8);
    document["services"][0]["actions"][1] =
        json!({ "kind": "changeDescription", "time": 22000, "description": long });
    document["services"][0]["actions"][2] = json!({
        "kind": "finishShuttleNewService", "time": 22200,
        "nextRef": "2B01", "otherRef": "3C01"
    });
    let mut page = open(document, cx);
    page.select("1A01", None);
    for index in 0..4 {
        let row = page.bounds(&format!("action-{index}"));
        assert!(f32::from(row.right()) <= detail_window::WIDTH);
        for part in ["up", "down", "remove"] {
            let button = page.bounds(&format!("action-{part}-{index}"));
            assert!(button.right() <= row.right(), "{part} {index}");
            assert!(f32::from(button.size.width) >= 16., "{part} {index}");
        }
        let toggle = page.bounds(&format!("action-row-{index}"));
        assert!(toggle.right() <= page.bounds(&format!("action-up-{index}")).left());
    }
}

#[gpui_kit::test]
fn the_selected_action_is_scrolled_to_once(cx: &mut TestAppContext) {
    let mut document = weekday();
    let [a, _] = detail_window::places();
    let actions: Vec<Value> = (0..50)
        .map(|n| json!({ "kind": "pass", "time": 22000 + n * 60, "location": a }))
        .collect();
    document["services"][0]["actions"] = json!(actions);
    let mut page = open_sized(document, 300., cx);
    page.select("1A01", None);
    let inside = |page: &mut Page<'_>, id: &str| {
        let row = page.bounds(id);
        let column = page.bounds("entry-detail");
        row.top() >= column.top() && row.bottom() <= column.bottom()
    };
    assert!(!inside(&mut page, "action-40"));
    page.change(|t| t.select_action(Some(40)));
    // The row is taller than the column, so its top is what shows.
    let column = page.bounds("entry-detail");
    let top = page.bounds("action-row-40").top();
    assert!(top >= column.top() && top < column.bottom());

    // The player scrolls away, and nothing pulls the column back.
    page.cx.simulate_event(gpui_kit::ScrollEvent {
        position: column.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.),
            gpui_kit::px(4000.),
        )),
        ..Default::default()
    });
    frame(page.cx);
    let away = page.bounds("action-40").top();
    assert!(away > column.bottom());
    page.change(|t| t.set_description("1A01", "Still here", None));
    assert_eq!(page.bounds("action-40").top(), away);

    // Moving the open action is a move of the selection.
    page.change(|t| t.move_action("1A01", 40, 39, None));
    let top = page.bounds("action-row-39").top();
    assert!(top >= column.top() && top < column.bottom());
}
