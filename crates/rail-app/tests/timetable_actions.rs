//! The action rows of the timetable editor, and the form of each kind.

#![cfg(test)]

mod detail_window;

use std::{sync::Arc, time::Instant};

use detail_window::{Page, common::frame, open, weekday};
use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use rail_core::{map::RailMap, timetable::Cell};
use rail_editor::timetable::{ACTION_KIND_OPTIONS, PickField};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
enum Kind {
    Time,
    Number,
    Words,
    Choice,
    Cell,
}

/// A field: its id, label, how it is filled, the key it fills, and what is put in.
type Field = (&'static str, &'static str, Kind, &'static str, &'static str);

const TIME: Field = ("action-time", "Time", Kind::Time, "time", "08:30");
const REAR: Field = ("action-rear", "Rear", Kind::Cell, "rear", "5");
const FRONT: Field = ("action-front", "Front", Kind::Cell, "front", "6");
const PARTNER: Field = (
    "action-partner",
    "Shuttle partner",
    Kind::Choice,
    "otherRef",
    "3C01",
);
const OTHER: Field = (
    "action-other",
    "Other service",
    Kind::Choice,
    "otherRef",
    "2B01",
);
const LOCATION: Field = ("action-location", "Location", Kind::Choice, "location", "");
const NEW_REF: Field = (
    "action-new",
    "Portion becomes",
    Kind::Choice,
    "newRef",
    "2B01",
);
const MASS: Field = (
    "action-mass",
    "Its share of mass (%)",
    Kind::Number,
    "massPercent",
    "30",
);
const POWER: Field = (
    "action-power",
    "Its share of power (%)",
    Kind::Number,
    "powerPercent",
    "40",
);

const fn from(label: &'static str) -> Field {
    ("action-from", label, Kind::Choice, "fromRef", "1A01")
}

const fn next(label: &'static str) -> Field {
    ("action-next", label, Kind::Choice, "nextRef", "2B01")
}

/// The web app's fields of each kind, in order. Fields side by side share a row.
fn fields(kind: &str) -> Vec<Vec<Field>> {
    let rows = |fields: &[Field]| fields.iter().map(|&f| vec![f]).collect();
    match kind {
        "startNew" => rows(&[TIME, REAR, FRONT]),
        "startNewShuttle" => rows(&[TIME, REAR, FRONT, PARTNER]),
        "startNewService" | "startFromSplit" => rows(&[TIME, from("From service")]),
        "startShuttle" => rows(&[TIME, from("From feeder service"), PARTNER]),
        "startFromShuttle" => rows(&[TIME, from("From shuttle service")]),
        "stop" => vec![
            vec![LOCATION],
            vec![
                ("action-arrive", "Arrive", Kind::Time, "arrive", "08:10"),
                ("action-depart", "Depart", Kind::Time, "depart", "08:20"),
            ],
            vec![(
                "action-dwell",
                "Minimum dwell (s)",
                Kind::Number,
                "minDwellSeconds",
                "45",
            )],
        ],
        "pass" => rows(&[TIME, LOCATION]),
        "changeDirection" | "finishExit" => rows(&[TIME]),
        "frontSplit" | "rearSplit" => vec![vec![TIME], vec![NEW_REF], vec![MASS, POWER]],
        "joinedBy" | "finishJoin" => rows(&[TIME, OTHER]),
        "changeDescription" => rows(&[
            TIME,
            (
                "action-description",
                "New description",
                Kind::Words,
                "description",
                "Fast to town",
            ),
        ]),
        "changeMaxSpeed" => rows(&[
            TIME,
            (
                "action-speed",
                "Maximum speed (km/h)",
                Kind::Number,
                "maxSpeedKmh",
                "90",
            ),
        ]),
        "finishNewService" => rows(&[TIME, next("Next service")]),
        "finishToShuttle" => rows(&[TIME, next("Shuttle service")]),
        "finishShuttleRemainHere" => rows(&[TIME, PARTNER]),
        "finishShuttleNewService" => rows(&[TIME, PARTNER, next("Next service")]),
        "finishRemainHere" => Vec::new(),
        other => panic!("no fields for {other}"),
    }
}

fn add(page: &mut Page<'_>, label: &str) {
    if label == "Remain here" {
        // The search also finds "Repeat shuttle or remain here", listed after it.
        page.click("add-action");
        page.write(label);
        page.keys("down down enter");
    } else {
        page.choose("add-action", label);
    }
}

fn open_action(page: &mut Page<'_>) -> Option<usize> {
    page.read(|t| t.selected_action())
}

fn fill(page: &mut Page<'_>, field: Field, at: usize) {
    let (id, label, how, key, typed) = field;
    let place = page.places[1].clone();
    let typed = if key == "location" { &place } else { typed };
    let wanted: Value = match how {
        Kind::Time => {
            page.replace(id, typed);
            let (h, m) = typed.split_once(':').unwrap();
            json!(f64::from(
                h.parse::<u32>().unwrap() * 3600 + m.parse::<u32>().unwrap() * 60
            ))
        }
        Kind::Number => {
            page.replace(id, typed);
            json!(typed.parse::<f64>().unwrap())
        }
        Kind::Words => {
            page.replace(id, typed);
            json!(typed)
        }
        Kind::Choice => {
            page.choose(&format!("{id}-select"), typed);
            json!(typed)
        }
        Kind::Cell => {
            page.replace(&format!("{id}-x"), typed);
            page.replace(&format!("{id}-y"), "7");
            json!({ "gx": typed.parse::<i32>().unwrap(), "gy": 7 })
        }
    };
    assert_eq!(page.action(2, at)[key], wanted, "{label}");
}

#[gpui_kit::test]
fn every_kind_is_added_and_every_field_of_its_form_is_kept(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("3C01", None);
    assert!(page.has("no-actions"));
    for option in ACTION_KIND_OPTIONS {
        let kind = option.kind.as_str();
        add(&mut page, option.label);
        assert_eq!(page.action(2, 0)["kind"], kind);
        assert_eq!(open_action(&mut page), Some(0), "{kind}");
        assert!(page.has("action-form"), "{kind}");

        let group = option.group.label();
        assert_eq!(page.has("action-kind"), group != "Along the way", "{kind}");
        let mut above = if page.has("action-kind") {
            assert_eq!(page.label("action-kind"), "Kind");
            page.bounds("action-kind").bottom()
        } else {
            page.bounds("action-row-0").bottom()
        };
        for row in fields(kind) {
            let top = page.bounds(row[0].0).top();
            assert!(top >= above, "{kind}: {} is out of order", row[0].1);
            for field in &row {
                assert!(
                    page.label(field.0).starts_with(field.1),
                    "{kind}: {}",
                    field.1
                );
                assert_eq!(page.bounds(field.0).top(), top, "{kind}: {}", field.1);
            }
            above = page.bounds(row[0].0).bottom();
            for field in row {
                fill(&mut page, field, 0);
            }
        }
        assert_eq!(page.has("action-exit-add"), kind == "finishExit");
        assert_eq!(page.has("action-remain"), kind == "finishRemainHere");

        let warns = !matches!(kind, "finishJoin" | "finishRemainHere");
        assert_eq!(page.has("action-warning"), warns, "{kind}");
        if warns {
            assert!(page.bounds("action-warning").top() >= above, "{kind}");
            page.click("action-warning");
            assert_eq!(page.action(2, 0)["warning"], true, "{kind}");
            page.click("action-warning");
            assert_eq!(page.action(2, 0).get("warning"), None, "{kind}");
        }
        page.click("action-remove-0");
        assert!(!page.has("action-form"), "{kind}");
        assert_eq!(page.service(2)["actions"], json!([]));
    }
}

#[gpui_kit::test]
fn a_new_action_takes_the_time_of_the_last_and_a_first_train(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("3C01", None);
    add(&mut page, "Start a new shuttle train");
    assert!(page.has("train-max"));
    page.replace("action-time", "09:00");
    add(&mut page, "Pass a location");
    assert_eq!(page.action(2, 1)["time"], json!(32400.0));
    assert_eq!(open_action(&mut page), Some(1));
    // The same kind again is another action, with boxes of its own.
    page.click("action-time");
    page.keys("cmd-a backspace");
    add(&mut page, "Pass a location");
    assert_eq!(open_action(&mut page), Some(2));
    assert_eq!(page.value("action-time"), "09:00");
}

#[gpui_kit::test]
fn a_moved_action_keeps_its_form_and_half_typed_text(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", None);
    page.click("action-row-1");
    assert_eq!(open_action(&mut page), Some(1));
    page.replace("action-depart", "9");

    page.click("action-down-1");
    assert_eq!(open_action(&mut page), Some(2));
    assert_eq!(page.action(0, 2)["kind"], "stop");
    assert_eq!(page.value("action-depart"), "9");
    // A neighbour passing it, and one going, move it too.
    page.click("action-up-3");
    assert_eq!(open_action(&mut page), Some(3));
    assert_eq!(page.value("action-depart"), "9");
    page.click("action-remove-0");
    assert_eq!(open_action(&mut page), Some(2));
    assert_eq!(page.value("action-depart"), "9");

    // What is typed after the move goes to the same action.
    page.replace("action-depart", "06:30");
    assert_eq!(page.action(0, 2)["depart"], json!(23400.0));

    page.click("action-remove-2");
    assert_eq!(open_action(&mut page), None);
    assert!(!page.has("action-form"));
}

#[gpui_kit::test]
fn two_actions_alike_do_not_share_boxes(cx: &mut TestAppContext) {
    let mut document = weekday();
    let pass = document["services"][0]["actions"][2].clone();
    document["services"][0]["actions"][1] = pass;
    let mut page = open(document, cx);
    page.select("1A01", Some(1));
    page.click("action-time");
    page.keys("cmd-a backspace");
    page.click("action-row-2");
    assert_eq!(page.value("action-time"), "06:10");
    page.replace("action-time", "07:00");
    assert_eq!(page.action(0, 2)["time"], json!(25200.0));
    assert_eq!(page.action(0, 1)["time"], json!(22200.0));

    // The open row's own button closes it.
    page.click("action-row-2");
    assert_eq!(open_action(&mut page), None);
}

#[gpui_kit::test]
fn the_form_closes_with_the_service(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", Some(0));
    assert!(page.has("action-form"));
    page.change(|t| t.remove_service("1A01", None, None));
    assert!(!page.has("action-form"));
    assert!(!page.has("action-0"));
}

#[gpui_kit::test]
fn an_undo_rewrites_half_typed_text(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", Some(2));
    page.replace("action-time", "07:00");
    page.replace("action-time", "8");
    page.change(|t| t.undo(None));
    assert_eq!(page.value("action-time"), "06:10");
    assert_eq!(page.action(0, 2)["time"], json!(22200.0));
}

#[gpui_kit::test]
fn the_kind_of_a_start_or_finish_is_changed_in_place(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("2B01", Some(0));
    let before = page.saved();
    page.choose("action-kind-select", "Start a new train");
    assert_eq!(page.action(1, 0)["kind"], "startNew");
    assert_eq!(page.action(1, 0)["time"], json!(25200.0));
    assert!(page.has("action-rear") && !page.has("action-from"));
    assert!(page.has("train-max"));
    page.change(|t| t.undo(None));
    assert_eq!(page.saved(), before);
    assert!(page.has("action-from") && !page.has("action-rear"));

    page.select("1A01", Some(3));
    page.choose("action-kind-select", "Leave the map");
    assert_eq!(page.action(0, 3)["kind"], "finishExit");
    assert_eq!(page.action(0, 3)["time"], json!(22200.0));
    page.replace("action-time", "06:12");
    page.choose("action-kind-select", "Join another train");
    assert_eq!(page.action(0, 3)["time"], json!(22320.0));
}

#[gpui_kit::test]
fn exits_are_added_edited_picked_and_removed(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", Some(3));
    page.choose("action-kind-select", "Leave the map");
    assert!(!page.has("action-exit-0"));
    page.click("action-exit-add");
    page.click("action-exit-add");
    assert_eq!(
        page.action(0, 3)["exits"],
        json!([{ "gx": 0, "gy": 0 }, { "gx": 0, "gy": 0 }])
    );
    assert_eq!(page.label("action-exit-1"), "Exit 2");
    page.replace("action-exit-1-x", "7");
    assert_eq!(page.action(0, 3)["exits"][1], json!({ "gx": 7, "gy": 0 }));

    page.click("action-exit-1-pick");
    let pick = page.read(|t| t.pending_cell_pick().cloned()).unwrap();
    assert_eq!((pick.service_ref.as_str(), pick.action_index), ("1A01", 3));
    assert_eq!((pick.field, pick.exit_index), (PickField::Exit, Some(1)));
    assert_eq!(
        page.label("action-exit-1-pick"),
        "Click the map to set Exit 2"
    );
    assert_eq!(page.label("action-exit-0-pick"), "Pick Exit 1 on the map");
    page.change(|t| t.complete_cell_pick(Cell { gx: 9, gy: 8 }, None));
    assert_eq!(page.value("action-exit-1-x"), "9");

    page.click("action-exit-0-remove");
    assert_eq!(page.action(0, 3)["exits"], json!([{ "gx": 9, "gy": 8 }]));
    assert_eq!(page.value("action-exit-0-x"), "9");
    assert!(!page.has("action-exit-1"));
}

#[gpui_kit::test]
fn a_cell_is_picked_and_pressing_again_keeps_picking(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", Some(0));
    page.click("action-front-pick");
    page.click("action-front-pick");
    let pick = page.read(|t| t.pending_cell_pick().cloned()).unwrap();
    assert_eq!((pick.field, pick.exit_index), (PickField::Front, None));
    let pressed = page
        .cx
        .update(|window, _| window.find("action-front-pick").checked());
    assert_eq!(pressed, Some(true));
    assert_eq!(page.label("action-rear-pick"), "Pick Rear on the map");
}

#[gpui_kit::test]
fn references_offer_the_service_itself_only_as_a_shuttle_partner(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("3C01", None);
    add(&mut page, "Start shuttle from feeder");
    page.choose("action-partner-select", "3C01");
    assert_eq!(page.action(2, 0)["otherRef"], "3C01");
    page.choose("action-from-select", "3C01");
    assert_eq!(page.action(2, 0)["fromRef"], "");
    page.keys("escape");

    let alone = json!({
        "version": 1, "startTime": 0,
        "services": [{ "ref": "1A01", "actions": [
            { "kind": "joinedBy", "time": 100, "otherRef": "" }
        ]}]
    });
    let alone = detail_window::parse(alone);
    page.change(|t| {
        t.load(alone, None);
        t.select_service(Some("1A01"), Some(0));
    });
    assert_eq!(
        page.label("action-other-empty"),
        "No other services to refer to yet."
    );
}

#[gpui_kit::test]
fn the_locations_follow_the_railway(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("3C01", None);
    add(&mut page, "Pass a location");
    assert!(page.has("action-location-select"));
    page.cx.update(|_, cx| {
        page.railway.update(cx, |railway, cx| {
            railway.load(Arc::new(RailMap::new()));
            cx.notify();
        });
    });
    frame(page.cx);
    assert_eq!(
        page.label("action-location-empty"),
        "This railway has no named platforms."
    );

    // A place the railway no longer has stays chosen, and flagged.
    page.select("1A01", Some(2));
    assert_eq!(page.label("action-location"), "Location, invalid");
}

#[gpui_kit::test]
fn a_keystroke_with_fifty_actions_is_quick(cx: &mut TestAppContext) {
    let mut document = weekday();
    let [a, _] = detail_window::places();
    let actions: Vec<Value> = (0..50)
        .map(|n| json!({ "kind": "pass", "time": 22000 + n * 60, "location": a }))
        .collect();
    document["services"][0]["actions"] = json!(actions);
    let mut page = open(document, cx);
    page.select("1A01", Some(0));
    page.click("description");
    let began = Instant::now();
    page.cx.simulate_input("abcdefghij");
    page.cx.run_until_parked();
    let each = began.elapsed() / 10;
    println!("a keystroke, 50 actions: {each:?}");
    assert!(each.as_millis() < 100, "{each:?}");
}

#[gpui_kit::test]
fn closing_the_row_stops_picking_its_cell(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", Some(0));
    page.click("action-front-pick");
    assert!(page.read(|t| t.pending_cell_pick().is_some()));
    page.click("action-row-0");
    assert_eq!(page.read(|t| t.pending_cell_pick().cloned()), None);
}

#[gpui_kit::test]
fn removing_an_exit_stops_picking_one(cx: &mut TestAppContext) {
    let mut page = open(weekday(), cx);
    page.select("1A01", Some(3));
    page.choose("action-kind-select", "Leave the map");
    page.click("action-exit-add");
    page.click("action-exit-add");
    page.click("action-exit-1-pick");
    page.click("action-exit-0-remove");
    assert_eq!(page.read(|t| t.pending_cell_pick().cloned()), None);
    assert_eq!(page.label("action-exit-0-pick"), "Pick Exit 1 on the map");
}
