use indexmap::{IndexMap, IndexSet};

use super::*;

fn bare(reference: &str) -> Service {
    service(json!({ "ref": reference, "actions": [] }))
}

/// why: a star marks a comment, as in a .ttb.
fn list(names: &[&str]) -> Timetable {
    let services: Vec<Service> = names.iter().map(|name| bare(name)).collect();
    let entries = names.iter().zip(&services).map(|(name, service)| {
        if name.starts_with('*') {
            TimetableEntry::Comment(name)
        } else {
            TimetableEntry::Service(service)
        }
    });
    with_entries(&create_empty_timetable(0.0), entries)
}

fn names<'a>(entries: &[PlacedEntry<'a>]) -> Vec<&'a str> {
    entries
        .iter()
        .map(|placed| match placed.entry {
            TimetableEntry::Service(service) => service.reference.as_str(),
            TimetableEntry::Comment(text) => text,
        })
        .collect()
}

fn insert(into: &Timetable, above: Option<usize>, reference: &str) -> InsertedEntry {
    insert_entry_below(into, above, TimetableEntry::Service(&bare(reference)))
}

fn with_comments(above: Value) -> Timetable {
    let comments: Vec<Value> = above
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, above)| json!({ "text": format!("c{i}"), "above": above }))
        .collect();
    parse_timetable(json!({
        "version": 1, "startTime": 0, "comments": comments,
        "services": [{ "ref": "1A01", "actions": [] }, { "ref": "2B01", "actions": [] }],
    }))
    .unwrap()
}

#[test]
fn puts_each_comment_after_the_services_above_it() {
    let parsed = with_comments(json!([0, 0, 1, 2]));
    let entries = entries_of(&parsed);
    assert_eq!(names(&entries), ["c0", "c1", "1A01", "c2", "2B01", "c3"]);
    let places: Vec<usize> = entries.iter().map(|e| e.at).collect();
    assert_eq!(places, [0, 1, 0, 2, 1, 3]);
}

#[test]
fn leaves_the_field_out_with_no_comments() {
    let saved = serde_json::to_value(with_comments(json!([]))).unwrap();
    assert_eq!(saved.get("comments"), None);
}

#[test]
fn opens_a_hand_edited_file_with_odd_places() {
    let parsed = with_comments(json!([99, 1.5, -3, "two", null]));
    assert_eq!(
        names(&entries_of(&parsed)),
        ["c2", "1A01", "2B01", "c1", "c0", "c3", "c4"]
    );
    let above: Vec<usize> = parsed.comments.iter().map(|c| c.above).collect();
    assert_eq!(above, [0, 2, 2, 2, 2]);
}

#[test]
fn settles_a_clash_in_the_prefix() {
    let unique = |reference: &str, taken: &[&str]| {
        let taken = taken.iter().map(|&s| s.to_owned()).collect();
        unique_ref(reference, &taken, &mut IndexMap::new())
    };
    assert_eq!(unique("1A01", &[]), "1A01");
    assert_eq!(unique("1A01", &["1A01"]), "2-1A01");
    assert_eq!(unique("1A01", &["1A01", "2-1A01"]), "3-1A01");
    assert_eq!(unique("ABCD1A01", &["ABCD1A01"]), "2-CD1A01");
}

#[test]
fn keeps_the_headcode_past_a_thousand_clashes() {
    let mut taken = IndexSet::from(["1A01".to_owned()]);
    for _ in 0..1200 {
        let free = unique_ref("1A01", &taken, &mut IndexMap::new());
        taken.insert(free);
    }
    assert_eq!(taken.len(), 1201);
    assert!(taken.iter().all(|r| r.len() <= 8 && r.ends_with("1A01")));
}

#[test]
fn advances_the_last_two_digits_of_a_headcode() {
    let headcodes = |reference: &str, increment: i64| {
        let service = service(json!({ "ref": reference, "actions": [], "repeat":
            { "intervalMinutes": 5, "headcodeIncrement": increment, "count": 3 } }));
        [0, 1, 2, 3].map(|run| repeat_headcode(&service, run))
    };
    assert_eq!(headcodes("2C98", 1), ["2C98", "2C99", "2C00", "2C01"]);
    assert_eq!(headcodes("X-2C01", -1), ["2C01", "2C00", "2C-1", "2C-2"]);
    assert_eq!(headcodes("2C1A", 1), ["2C1A", "2C02", "2C03", "2C04"]);
    assert_eq!(headcodes("SHED", 1), ["SHED"; 4]);
    assert_eq!(headcodes("é1", 1), ["é1"; 4]);
}

#[test]
fn inserts_below_the_place_named_or_at_the_end() {
    let from = list(&["1A01", "2B01"]);
    let below = insert(&from, Some(0), "3C01");
    assert_eq!(refs(&below.timetable), ["1A01", "3C01", "2B01"]);
    assert_eq!(below.at, 1);
    let last = insert(&from, None, "3C01");
    assert_eq!(refs(&last.timetable), ["1A01", "2B01", "3C01"]);
}

#[test]
fn leaves_comments_in_place_around_a_new_service() {
    let from = list(&["*Up", "1A01", "*Down", "2B01", "*End"]);
    for (above, after) in [
        (Some(0), ["*Up", "9Z99", "1A01", "*Down", "2B01", "*End"]),
        (Some(1), ["*Up", "1A01", "9Z99", "*Down", "2B01", "*End"]),
        (None, ["*Up", "1A01", "*Down", "2B01", "*End", "9Z99"]),
    ] {
        let added = insert(&from, above, "9Z99");
        let shown = names(&entries_of(&added.timetable));
        assert_eq!(shown, after);
        assert_eq!(shown[added.at], "9Z99");
    }
}

#[test]
fn gives_a_new_service_a_free_reference() {
    for (taken, wanted, given) in [
        (&["2B01"][..], "1A01", "1A01"),
        (&["1A01"], "1A01", "1A02"),
        (&["1A01", "1A02", "1A03"], "1A01", "1A04"),
        (&["1A99"], "1A99", "1A00"),
        (&["2-1A09"], "2-1A09", "2-1A10"),
        (&["SHUNT"], "SHUNT", "2-SHUNT"),
        (&["1AB1"], "1AB1", "2-1AB1"),
        (&["é"], "é", "2-é"),
    ] {
        let added = insert(&list(taken), None, wanted);
        assert_eq!(refs(&added.timetable).last(), Some(&given));
    }
    let all: Vec<String> = (0..100).map(|n| format!("1A{n:02}")).collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let added = insert(&list(&all), None, "1A50");
    assert_eq!(refs(&added.timetable).last(), Some(&"2-1A50"));
}

#[test]
fn moves_an_entry_past_its_neighbour() {
    use MoveDirection::{Down, Up};
    let from = list(&["1A01", "*Down", "2B01"]);
    for (at, direction, after) in [
        (2, Up, ["1A01", "2B01", "*Down"]),
        (0, Down, ["*Down", "1A01", "2B01"]),
        (1, Up, ["*Down", "1A01", "2B01"]),
        (1, Down, ["1A01", "2B01", "*Down"]),
    ] {
        let moved = move_entry(&from, at, direction).unwrap();
        assert_eq!(names(&entries_of(&moved)), after);
    }
    assert_eq!(move_entry(&from, 0, Up), None);
    assert_eq!(move_entry(&from, 2, Down), None);
    assert_eq!(move_entry(&from, 3, Up), None);
}

#[test]
fn puts_comments_first_in_a_sorted_list() {
    let from = list(&["2B01", "*Up", "1A01", "*Down"]);
    let stored = entries_in_order(&from, ServiceOrder::Timetable);
    assert_eq!(names(&stored), ["2B01", "*Up", "1A01", "*Down"]);
    let sorted = entries_in_order(&from, ServiceOrder::Reference);
    assert_eq!(names(&sorted), ["*Up", "*Down", "1A01", "2B01"]);
    let places: Vec<usize> = sorted.iter().map(|e| e.at).collect();
    assert_eq!(places, [0, 1, 1, 0]);
}

#[test]
fn gives_each_services_stored_place_in_any_order() {
    let at = |reference: &str, time: f64| {
        service(json!({ "ref": reference, "actions": [
            { "kind": "pass", "time": time, "location": "Ashfield" },
            { "kind": "pass", "time": 0, "location": "Barton" },
        ] }))
    };
    let services = [
        bare("2B01"),
        at("a1", 200.0),
        service(json!({ "ref": "2-1A01", "actions": [{ "kind": "finishRemainHere" }] })),
        at("1A01", 300.0),
        at("Z9", 200.0),
        at("1A01", 100.0),
    ];
    for (order, places) in [
        (ServiceOrder::Timetable, [0, 1, 2, 3, 4, 5]),
        (ServiceOrder::Reference, [3, 5, 2, 0, 4, 1]),
        (ServiceOrder::Time, [5, 1, 4, 3, 0, 2]),
    ] {
        let sorted = services_in_order(&services, order);
        assert_eq!(sorted.iter().map(|s| s.at).collect::<Vec<_>>(), places);
        assert!(
            sorted
                .iter()
                .all(|s| std::ptr::eq(s.service, &services[s.at]))
        );
    }
}
